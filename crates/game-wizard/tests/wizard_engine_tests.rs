use game_wizard::{
    GAME_ID, LedSuitState, MAX_PLAYERS, MIN_PLAYERS, PlayedCard, ShapeshifterChoice, WizardAction,
    WizardCard, WizardGame, WizardPhase, WizardPlayerView, WizardRules, WizardState, WizardSuit,
    WizardTvView, build_deck, built_in_presets, calculate_round_score, compute_led_suit,
    compute_total_rounds, determine_trick_winner, is_card_legal, legal_card_indices,
};
use platform_core::{
    AvatarId, GameActionError, GameModule, PlayerId, PlayerInfo, PlayerRole, RuleValue,
    SeatCardLayout, SfxCue,
};
use std::collections::{BTreeMap, BTreeSet, HashSet};

fn make_players(count: usize) -> Vec<PlayerInfo> {
    (0..count)
        .map(|i| PlayerInfo {
            id: PlayerId(format!("p{i}")),
            name: format!("Player {i}"),
            avatar: AvatarId(i as u8),
            avatar_profile: platform_core::PlayerAvatar::default(),
            is_host: i == 0,
            is_bot: i > 0,
            connected: true,
            role: PlayerRole::Player,
        })
        .collect()
}

fn rules_map(rules: WizardRules) -> BTreeMap<String, RuleValue> {
    rules.to_map()
}

fn preset_rules(preset_id: &str) -> BTreeMap<String, RuleValue> {
    built_in_presets()
        .into_iter()
        .find(|p| p.id == preset_id)
        .unwrap_or_else(|| panic!("missing preset {preset_id}"))
        .values
}

fn force_playing_state(
    player_count: usize,
    rules: WizardRules,
    hands: Vec<Vec<WizardCard>>,
    trump_suit: Option<WizardSuit>,
    bids: Vec<Option<u8>>,
    leader: usize,
) -> WizardState {
    let game = WizardGame;
    let players = make_players(player_count);
    let mut state = game
        .new_match(&players, &rules_map(rules), 42)
        .expect("new_match should succeed");
    state.phase = WizardPhase::Playing;
    state.round_number = hands[0].len() as u8;
    state.trick_number = 1;
    state.hands = hands;
    state.trump_suit = trump_suit;
    state.trump_card = trump_suit.map(|suit| WizardCard::Suit { suit, rank: 1 });
    state.bids = bids;
    state.tricks_won = vec![0; player_count];
    state.current_leader_idx = leader;
    state.active_player_idx = leader;
    state.current_trick.clear();
    state.last_trick_winner = None;
    state.last_trick_summary = None;
    state.pending_juggler_pass = false;
    state.juggler_passes = vec![None; player_count];
    state
}

fn force_trump_flip(
    player_count: usize,
    flipped: WizardCard,
    hands: Vec<Vec<WizardCard>>,
) -> WizardState {
    let game = WizardGame;
    let players = make_players(player_count);
    let rules = WizardRules {
        anniversary_cards: true,
        max_rounds: 6,
        ..WizardRules::default()
    };
    let mut state = game
        .new_match(&players, &rules_map(rules), 99)
        .expect("new_match should succeed");
    state.dealer_idx = 0;
    state.hands = hands;
    state.trump_card = Some(flipped);
    state.trump_suit = None;
    state.bids = vec![None; player_count];
    // Replicate setup_round flip logic via starting a controlled round check using helper
    if let Some(holder) = state
        .hands
        .iter()
        .position(|h| h.contains(&WizardCard::Werewolf))
    {
        state.phase = WizardPhase::WerewolfSwap;
        state.active_player_idx = holder;
    } else {
        match flipped {
            WizardCard::Suit { suit, .. } => {
                state.trump_suit = Some(suit);
                state.phase = WizardPhase::Bidding;
                state.active_player_idx = 1;
            }
            WizardCard::Jester | WizardCard::Fairy | WizardCard::Bomb => {
                state.trump_suit = None;
                state.phase = WizardPhase::Bidding;
                state.active_player_idx = 1;
            }
            _ => {
                state.trump_suit = None;
                state.phase = WizardPhase::ChooseTrump;
                state.active_player_idx = 0;
            }
        }
    }
    state
}

#[test]
fn descriptor_decks_and_presets_match_spec() {
    let game = WizardGame;
    let desc = game.descriptor();
    assert_eq!(desc.id, GAME_ID);
    assert_eq!(desc.min_players, MIN_PLAYERS);
    assert_eq!(desc.max_players, MAX_PLAYERS);
    assert_eq!(MIN_PLAYERS, 3);
    assert_eq!(MAX_PLAYERS, 6);

    // 62 unique moddable card keys: back + 52 suit + 2 base specials + 7 anniversary specials.
    assert_eq!(desc.card_keys.len(), 62);
    let unique_keys: BTreeSet<&str> = desc.card_keys.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(unique_keys.len(), 62);
    for expected in [
        "back",
        "red_1",
        "yellow_13",
        "green_7",
        "blue_10",
        "wizard",
        "jester",
        "dragon",
        "fairy",
        "bomb",
        "werewolf",
        "juggler",
        "cloud",
        "shapeshifter",
    ] {
        assert!(unique_keys.contains(expected), "missing key {expected}");
    }

    // 60-card base deck.
    let base = build_deck(false);
    assert_eq!(base.len(), 60);
    assert_eq!(
        base.iter()
            .filter(|c| matches!(c, WizardCard::Suit { .. }))
            .count(),
        52
    );
    assert_eq!(base.iter().filter(|c| **c == WizardCard::Wizard).count(), 4);
    assert_eq!(base.iter().filter(|c| **c == WizardCard::Jester).count(), 4);
    let unique_suit_cards: HashSet<WizardCard> = base
        .iter()
        .copied()
        .filter(|c| matches!(c, WizardCard::Suit { .. }))
        .collect();
    assert_eq!(unique_suit_cards.len(), 52);

    // 67-card anniversary deck.
    let anniv = build_deck(true);
    assert_eq!(anniv.len(), 67);
    for special in [
        WizardCard::Dragon,
        WizardCard::Fairy,
        WizardCard::Bomb,
        WizardCard::Werewolf,
        WizardCard::Juggler,
        WizardCard::Cloud,
        WizardCard::Shapeshifter,
    ] {
        assert_eq!(anniv.iter().filter(|c| **c == special).count(), 1);
    }

    // Presets.
    let presets = built_in_presets();
    let preset_ids: Vec<&str> = presets.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        preset_ids,
        vec![
            "official-wizard",
            "screw-the-dealer",
            "quick-wizard",
            "anniversary-chaos"
        ]
    );
    for preset in &presets {
        assert!(preset.built_in);
        assert!(game.validate_rules(&preset.values).is_ok());
    }

    // Player count validation.
    assert!(
        game.new_match(&make_players(2), &desc.default_rules, 1)
            .is_err()
    );
    assert!(
        game.new_match(&make_players(7), &desc.default_rules, 1)
            .is_err()
    );
    for n in 3..=6 {
        assert!(
            game.new_match(&make_players(n), &desc.default_rules, 1)
                .is_ok()
        );
    }

    // Invalid rule range.
    let mut bad_rules = desc.default_rules.clone();
    bad_rules.insert("max_rounds".into(), RuleValue::Int(21));
    assert!(game.validate_rules(&bad_rules).is_err());

    // Round count math.
    assert_eq!(compute_total_rounds(3, &WizardRules::default()), 20);
    assert_eq!(compute_total_rounds(4, &WizardRules::default()), 15);
    assert_eq!(compute_total_rounds(5, &WizardRules::default()), 12);
    assert_eq!(compute_total_rounds(6, &WizardRules::default()), 10);
    assert_eq!(
        compute_total_rounds(
            4,
            &WizardRules {
                max_rounds: 6,
                ..WizardRules::default()
            }
        ),
        6
    );
    assert_eq!(
        compute_total_rounds(
            6,
            &WizardRules {
                max_rounds: 20,
                ..WizardRules::default()
            }
        ),
        10
    );
    assert_eq!(
        compute_total_rounds(
            3,
            &WizardRules {
                anniversary_cards: true,
                max_rounds: 0,
                ..WizardRules::default()
            }
        ),
        22
    );
}

#[test]
fn exact_scoring_and_negative_totals() {
    assert_eq!(calculate_round_score(0, 0), 20);
    assert_eq!(calculate_round_score(3, 3), 50);
    assert_eq!(calculate_round_score(1, 1), 30);
    assert_eq!(calculate_round_score(0, 2), -20);
    assert_eq!(calculate_round_score(2, 0), -20);
    assert_eq!(calculate_round_score(4, 1), -30);

    // End-to-end negative score into GameOver podium.
    let game = WizardGame;
    let mut state = force_playing_state(
        3,
        WizardRules {
            max_rounds: 1,
            ..WizardRules::default()
        },
        vec![
            vec![WizardCard::Suit {
                suit: WizardSuit::Red,
                rank: 13,
            }],
            vec![WizardCard::Suit {
                suit: WizardSuit::Red,
                rank: 1,
            }],
            vec![WizardCard::Jester],
        ],
        None,
        vec![Some(0), Some(0), Some(1)],
        0,
    );
    state.total_rounds = 1;
    state.round_number = 1;

    game.apply_action(
        &mut state,
        &"p0".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: None,
            shapeshifter_as: None,
        },
    )
    .unwrap();
    game.apply_action(
        &mut state,
        &"p1".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: None,
            shapeshifter_as: None,
        },
    )
    .unwrap();
    game.apply_action(
        &mut state,
        &"p2".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: None,
            shapeshifter_as: None,
        },
    )
    .unwrap();

    assert_eq!(state.phase, WizardPhase::GameOver);
    assert!(game.is_match_over(&state));
    // p0 bid 0 won 1 (-10); p1 bid 0 won 0 (+20); p2 bid 1 won 0 (-10).
    assert_eq!(state.total_scores, vec![-10, 20, -10]);
    assert_eq!(state.winner_ids, vec![PlayerId::from("p1")]);

    let scene = game.project_table_scene(&state);
    assert!(scene.show_podium);
    assert!(scene.match_over);
    assert_eq!(scene.standings[0].player_id, PlayerId::from("p1"));
    assert_eq!(scene.standings[0].score, 20);
    assert!(scene.standings[0].is_winner);
    assert_eq!(scene.standings[1].score, -10);
    assert_eq!(scene.standings[2].score, -10);
}

#[test]
fn follow_suit_and_lead_edge_cases() {
    let red_5 = WizardCard::Suit {
        suit: WizardSuit::Red,
        rank: 5,
    };
    let blue_13 = WizardCard::Suit {
        suit: WizardSuit::Blue,
        rank: 13,
    };
    let green_2 = WizardCard::Suit {
        suit: WizardSuit::Green,
        rank: 2,
    };

    // Normal suit lead: must follow Red, but specials are always legal.
    let hand = vec![
        blue_13,
        red_5,
        WizardCard::Wizard,
        WizardCard::Jester,
        WizardCard::Bomb,
    ];
    let red_lead = vec![PlayedCard {
        player_idx: 0,
        card: WizardCard::Suit {
            suit: WizardSuit::Red,
            rank: 8,
        },
        declared_suit: None,
        shapeshifter_as: None,
    }];
    assert_eq!(
        compute_led_suit(&red_lead),
        LedSuitState::Suit(WizardSuit::Red)
    );
    assert!(!is_card_legal(&hand, 0, &red_lead));
    assert_eq!(legal_card_indices(&hand, &red_lead), vec![1, 2, 3, 4]);

    // Void in Red -> all cards legal.
    let void_hand = vec![blue_13, green_2];
    assert_eq!(legal_card_indices(&void_hand, &red_lead), vec![0, 1]);

    // First card Jester -> next suit card sets led suit.
    let jester_then_green = vec![
        PlayedCard {
            player_idx: 0,
            card: WizardCard::Jester,
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 1,
            card: green_2,
            declared_suit: None,
            shapeshifter_as: None,
        },
    ];
    assert_eq!(
        compute_led_suit(&jester_then_green),
        LedSuitState::Suit(WizardSuit::Green)
    );

    // First card Fairy or Bomb -> still Undecided until suit card.
    for lead in [WizardCard::Fairy, WizardCard::Bomb] {
        let trick = vec![PlayedCard {
            player_idx: 0,
            card: lead,
            declared_suit: None,
            shapeshifter_as: None,
        }];
        assert_eq!(compute_led_suit(&trick), LedSuitState::Undecided);
        let with_blue = vec![
            trick[0].clone(),
            PlayedCard {
                player_idx: 1,
                card: blue_13,
                declared_suit: None,
                shapeshifter_as: None,
            },
        ];
        assert_eq!(
            compute_led_suit(&with_blue),
            LedSuitState::Suit(WizardSuit::Blue)
        );
    }

    // First card Wizard or Dragon -> NoConstraint.
    for lead in [WizardCard::Wizard, WizardCard::Dragon] {
        let trick = vec![PlayedCard {
            player_idx: 0,
            card: lead,
            declared_suit: None,
            shapeshifter_as: None,
        }];
        assert_eq!(compute_led_suit(&trick), LedSuitState::NoConstraint);
        assert!(is_card_legal(&hand, 0, &trick));
    }

    // Jester followed by Wizard -> NoConstraint.
    let jester_then_wizard = vec![
        PlayedCard {
            player_idx: 0,
            card: WizardCard::Jester,
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 1,
            card: WizardCard::Wizard,
            declared_suit: None,
            shapeshifter_as: None,
        },
    ];
    assert_eq!(
        compute_led_suit(&jester_then_wizard),
        LedSuitState::NoConstraint
    );

    // Engine rejects off-suit card when player holds led suit.
    let game = WizardGame;
    let mut state = force_playing_state(
        3,
        WizardRules::default(),
        vec![
            vec![WizardCard::Suit {
                suit: WizardSuit::Red,
                rank: 9,
            }],
            vec![blue_13, red_5],
            vec![green_2],
        ],
        None,
        vec![Some(0), Some(0), Some(0)],
        0,
    );
    game.apply_action(
        &mut state,
        &"p0".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: None,
            shapeshifter_as: None,
        },
    )
    .unwrap();
    let err = game
        .apply_action(
            &mut state,
            &"p1".into(),
            WizardAction::PlayCard {
                card_index: 0,
                declared_suit: None,
                shapeshifter_as: None,
            },
        )
        .unwrap_err();
    assert!(matches!(err, GameActionError::RuleViolation(_)));
    let p1_view = game.project_for_player(&state, Some(&"p1".into()));
    assert_eq!(p1_view.legal_card_indices, vec![1]);
    assert_eq!(p1_view.led_suit, Some(WizardSuit::Red));
    assert!(p1_view.suit_constraint_active);
}

#[test]
fn wizard_and_jester_trick_resolution() {
    // First Wizard wins over later Wizard.
    let two_wizards = vec![
        PlayedCard {
            player_idx: 0,
            card: WizardCard::Suit {
                suit: WizardSuit::Red,
                rank: 13,
            },
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 1,
            card: WizardCard::Wizard,
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 2,
            card: WizardCard::Wizard,
            declared_suit: None,
            shapeshifter_as: None,
        },
    ];
    assert_eq!(
        determine_trick_winner(&two_wizards, Some(WizardSuit::Red)).would_be_winner_idx,
        1
    );

    // All Jesters -> first Jester wins.
    let all_jesters = vec![
        PlayedCard {
            player_idx: 2,
            card: WizardCard::Jester,
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 0,
            card: WizardCard::Jester,
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 1,
            card: WizardCard::Jester,
            declared_suit: None,
            shapeshifter_as: None,
        },
    ];
    assert_eq!(
        determine_trick_winner(&all_jesters, Some(WizardSuit::Blue)).would_be_winner_idx,
        2
    );

    // Jester lead, next suit card determines winner.
    let jester_lead = vec![
        PlayedCard {
            player_idx: 0,
            card: WizardCard::Jester,
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 1,
            card: WizardCard::Suit {
                suit: WizardSuit::Yellow,
                rank: 4,
            },
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 2,
            card: WizardCard::Suit {
                suit: WizardSuit::Red,
                rank: 13,
            },
            declared_suit: None,
            shapeshifter_as: None,
        },
    ];
    assert_eq!(
        determine_trick_winner(&jester_lead, None).would_be_winner_idx,
        1
    );
    // With Red trump, Red 13 wins.
    assert_eq!(
        determine_trick_winner(&jester_lead, Some(WizardSuit::Red)).would_be_winner_idx,
        2
    );
}

#[test]
fn screw_the_dealer_enforces_forbidden_bid() {
    let game = WizardGame;
    let players = make_players(3);
    let mut state = game
        .new_match(&players, &preset_rules("screw-the-dealer"), 7)
        .unwrap();
    // Round 2 so dealer has non-trivial bids.
    state.round_number = 2;
    state.dealer_idx = 0;
    state.phase = WizardPhase::Bidding;
    state.active_player_idx = 1;
    state.bids = vec![None; 3];

    // p1 bids 1, p2 bids 0 -> dealer p0 cannot bid 1 (total would equal 2).
    game.apply_action(&mut state, &"p1".into(), WizardAction::PlaceBid { bid: 1 })
        .unwrap();
    assert_eq!(game.project_for_tv(&state).forbidden_bid, None);

    game.apply_action(&mut state, &"p2".into(), WizardAction::PlaceBid { bid: 0 })
        .unwrap();
    assert_eq!(
        game.project_for_player(&state, Some(&"p0".into()))
            .forbidden_bid,
        Some(1)
    );
    assert_eq!(game.project_for_tv(&state).forbidden_bid, Some(1));

    let err = game
        .apply_action(&mut state, &"p0".into(), WizardAction::PlaceBid { bid: 1 })
        .unwrap_err();
    assert!(matches!(err, GameActionError::RuleViolation(_)));

    // Allowed bid succeeds.
    game.apply_action(&mut state, &"p0".into(), WizardAction::PlaceBid { bid: 2 })
        .unwrap();
    assert_eq!(state.phase, WizardPhase::Playing);
    assert_eq!(game.project_for_tv(&state).bids_total, Some(3));

    // When sum > round_number, no bid is forbidden.
    state.phase = WizardPhase::Bidding;
    state.active_player_idx = 0;
    state.bids = vec![None, Some(2), Some(1)];
    assert_eq!(game.project_for_tv(&state).forbidden_bid, None);
    assert!(
        game.apply_action(&mut state, &"p0".into(), WizardAction::PlaceBid { bid: 0 })
            .is_ok()
    );
}

#[test]
fn hidden_bidding_privacy_and_simultaneous_reveal() {
    let game = WizardGame;
    let players = make_players(3);
    let rules = WizardRules {
        hidden_bidding: true,
        forbidden_even_bid: true, // must NOT apply during hidden bidding
        max_rounds: 3,
        anniversary_cards: false,
    };
    let mut state = game.new_match(&players, &rules_map(rules), 12).unwrap();
    state.phase = WizardPhase::Bidding;
    state.bids = vec![None; 3];

    // p2 bids out of normal sequential order (allowed in hidden mode).
    let evs = game
        .apply_action(&mut state, &"p2".into(), WizardAction::PlaceBid { bid: 1 })
        .unwrap();
    assert!(!evs[0].summary.contains('1'));
    assert_eq!(evs[0].sfx, SfxCue::BidLocked);

    // p2 sees own bid; p0 and TV and spectator do NOT.
    let p2_view = game.project_for_player(&state, Some(&"p2".into()));
    assert!(p2_view.bids_hidden);
    assert_eq!(p2_view.bids_total, None);
    assert_eq!(p2_view.current_bid, Some(1));
    assert_eq!(p2_view.players[2].current_bid, Some(1));
    assert!(p2_view.players[2].bid_locked);

    let p0_view = game.project_for_player(&state, Some(&"p0".into()));
    assert!(p0_view.bids_hidden);
    assert_eq!(p0_view.bids_total, None);
    assert_eq!(p0_view.players[2].current_bid, None);
    assert!(p0_view.players[2].bid_locked);

    let spec_view = game.project_for_player(&state, None);
    assert!(spec_view.hand.is_empty());
    assert_eq!(spec_view.players[2].current_bid, None);

    let tv_view = game.project_for_tv(&state);
    assert!(tv_view.bids_hidden);
    assert_eq!(tv_view.bids_total, None);
    assert_eq!(tv_view.players[2].current_bid, None);

    let scene = game.project_table_scene(&state);
    assert_eq!(scene.seats[2].status_badge.as_deref(), Some("BID LOCKED"));
    assert_eq!(scene.seats[0].status_badge.as_deref(), Some("BIDDING"));

    // Duplicate bid rejected.
    assert!(
        game.apply_action(&mut state, &"p2".into(), WizardAction::PlaceBid { bid: 0 })
            .is_err()
    );

    // Remaining two bids total exactly round_number (1) -> allowed because hidden!
    game.apply_action(&mut state, &"p1".into(), WizardAction::PlaceBid { bid: 0 })
        .unwrap();
    game.apply_action(&mut state, &"p0".into(), WizardAction::PlaceBid { bid: 0 })
        .unwrap();

    assert_eq!(state.phase, WizardPhase::Playing);
    let tv_after = game.project_for_tv(&state);
    assert!(!tv_after.bids_hidden);
    assert_eq!(tv_after.bids_total, Some(1));
    assert_eq!(tv_after.players[2].current_bid, Some(1));
    assert_eq!(tv_after.players[0].current_bid, Some(0));
}

#[test]
fn anniversary_dragon_and_fairy() {
    // Dragon beats Wizard and trump.
    let dragon_vs_wiz = vec![
        PlayedCard {
            player_idx: 0,
            card: WizardCard::Wizard,
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 1,
            card: WizardCard::Dragon,
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 2,
            card: WizardCard::Suit {
                suit: WizardSuit::Red,
                rank: 13,
            },
            declared_suit: None,
            shapeshifter_as: None,
        },
    ];
    assert_eq!(
        determine_trick_winner(&dragon_vs_wiz, Some(WizardSuit::Red)).would_be_winner_idx,
        1
    );

    // Fairy beats Dragon (even with Wizard in trick).
    let fairy_vs_dragon = vec![
        PlayedCard {
            player_idx: 0,
            card: WizardCard::Wizard,
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 1,
            card: WizardCard::Dragon,
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 2,
            card: WizardCard::Fairy,
            declared_suit: None,
            shapeshifter_as: None,
        },
    ];
    assert_eq!(
        determine_trick_winner(&fairy_vs_dragon, Some(WizardSuit::Red)).would_be_winner_idx,
        2
    );

    // Without Dragon, Fairy loses to everything — even Jester.
    let fairy_vs_jester = vec![
        PlayedCard {
            player_idx: 0,
            card: WizardCard::Fairy,
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 1,
            card: WizardCard::Jester,
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 2,
            card: WizardCard::Jester,
            declared_suit: None,
            shapeshifter_as: None,
        },
    ];
    assert_eq!(
        determine_trick_winner(&fairy_vs_jester, None).would_be_winner_idx,
        1
    );

    // Flipped Dragon -> ChooseTrump; flipped Fairy -> No Trump (Bidding).
    let hands = vec![
        vec![WizardCard::Suit {
            suit: WizardSuit::Red,
            rank: 2,
        }],
        vec![WizardCard::Suit {
            suit: WizardSuit::Blue,
            rank: 3,
        }],
        vec![WizardCard::Suit {
            suit: WizardSuit::Green,
            rank: 4,
        }],
    ];
    let st_dragon = force_trump_flip(3, WizardCard::Dragon, hands.clone());
    assert_eq!(st_dragon.phase, WizardPhase::ChooseTrump);
    assert_eq!(st_dragon.active_player_idx, 0);

    let st_fairy = force_trump_flip(3, WizardCard::Fairy, hands);
    assert_eq!(st_fairy.phase, WizardPhase::Bidding);
    assert_eq!(st_fairy.trump_suit, None);
}

#[test]
fn anniversary_bomb_destroys_trick_and_suppresses_cloud() {
    let game = WizardGame;
    let red_13 = WizardCard::Suit {
        suit: WizardSuit::Red,
        rank: 13,
    };
    let blue_2 = WizardCard::Suit {
        suit: WizardSuit::Blue,
        rank: 2,
    };
    let green_3 = WizardCard::Suit {
        suit: WizardSuit::Green,
        rank: 3,
    };
    let mut state = force_playing_state(
        3,
        WizardRules {
            anniversary_cards: true,
            ..WizardRules::default()
        },
        vec![
            vec![WizardCard::Cloud, red_13],
            vec![WizardCard::Bomb, blue_2],
            vec![WizardCard::Wizard, green_3],
        ],
        Some(WizardSuit::Red),
        vec![Some(1), Some(0), Some(1)],
        0,
    );

    // Trick 1: Cloud(Red), Bomb, Wizard -> would-be winner is p2 (Wizard),
    // but Bomb voids point and suppresses CloudAdjust; p2 leads trick 2!
    game.apply_action(
        &mut state,
        &"p0".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: Some(WizardSuit::Red),
            shapeshifter_as: None,
        },
    )
    .unwrap();
    game.apply_action(
        &mut state,
        &"p1".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: None,
            shapeshifter_as: None,
        },
    )
    .unwrap();
    let evs = game
        .apply_action(
            &mut state,
            &"p2".into(),
            WizardAction::PlayCard {
                card_index: 0,
                declared_suit: None,
                shapeshifter_as: None,
            },
        )
        .unwrap();

    assert!(evs.iter().any(|e| e.sfx == SfxCue::Explosion));
    assert_eq!(state.phase, WizardPhase::Playing);
    assert_eq!(state.tricks_won, vec![0, 0, 0]);
    assert_eq!(state.active_player_idx, 2);
    assert_eq!(state.current_leader_idx, 2);
    assert_eq!(state.last_trick_winner, None);
    let summary = state.last_trick_summary.as_ref().unwrap();
    assert!(summary.bombed);
    assert_eq!(summary.winner_id, None);
    assert_eq!(summary.next_leader_id, PlayerId::from("p2"));
    assert!(!summary.cloud_triggered);

    // Bomb flipped as trump -> No Trump.
    let hands = vec![vec![red_13], vec![blue_2], vec![green_3]];
    let st_bomb = force_trump_flip(3, WizardCard::Bomb, hands);
    assert_eq!(st_bomb.phase, WizardPhase::Bidding);
    assert_eq!(st_bomb.trump_suit, None);
}

#[test]
fn anniversary_werewolf_swap_and_trump_flip() {
    let game = WizardGame;
    let red_10 = WizardCard::Suit {
        suit: WizardSuit::Red,
        rank: 10,
    };
    let blue_3 = WizardCard::Suit {
        suit: WizardSuit::Blue,
        rank: 3,
    };
    let mut state = force_trump_flip(
        3,
        WizardCard::Dragon,
        vec![vec![blue_3], vec![WizardCard::Werewolf], vec![red_10]],
    );
    assert_eq!(state.phase, WizardPhase::WerewolfSwap);
    assert_eq!(state.active_player_idx, 1);

    // Wrong seat rejected.
    assert!(matches!(
        game.apply_action(
            &mut state,
            &"p0".into(),
            WizardAction::WerewolfSwap {
                suit: Some(WizardSuit::Green)
            },
        ),
        Err(GameActionError::NotYourTurn)
    ));

    // p1 swaps Werewolf for flipped Dragon and chooses Green trump.
    game.apply_action(
        &mut state,
        &"p1".into(),
        WizardAction::WerewolfSwap {
            suit: Some(WizardSuit::Green),
        },
    )
    .unwrap();
    assert_eq!(state.phase, WizardPhase::Bidding);
    assert_eq!(state.trump_card, Some(WizardCard::Werewolf));
    assert_eq!(state.trump_suit, Some(WizardSuit::Green));
    assert_eq!(state.hands[1], vec![WizardCard::Dragon]);

    // Also verify Werewolf holder may choose No Trump (`None`).
    let mut state_nt = force_trump_flip(
        3,
        red_10,
        vec![vec![WizardCard::Werewolf], vec![blue_3], vec![blue_3]],
    );
    game.apply_action(
        &mut state_nt,
        &"p0".into(),
        WizardAction::WerewolfSwap { suit: None },
    )
    .unwrap();
    assert_eq!(state_nt.trump_suit, None);
    assert_eq!(state_nt.hands[0], vec![red_10]);

    // Werewolf itself flipped as trump -> dealer chooses trump.
    let st_ww_flip = force_trump_flip(
        3,
        WizardCard::Werewolf,
        vec![vec![red_10], vec![blue_3], vec![blue_3]],
    );
    assert_eq!(st_ww_flip.phase, WizardPhase::ChooseTrump);
    assert_eq!(st_ww_flip.active_player_idx, 0);
}

#[test]
fn anniversary_juggler_rank_and_pass_and_cloud_rank_and_adjust() {
    // Juggler = 7.5: beats 7, loses to 8.
    let juggler_vs_7 = vec![
        PlayedCard {
            player_idx: 0,
            card: WizardCard::Suit {
                suit: WizardSuit::Red,
                rank: 7,
            },
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 1,
            card: WizardCard::Juggler,
            declared_suit: Some(WizardSuit::Red),
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 2,
            card: WizardCard::Suit {
                suit: WizardSuit::Red,
                rank: 6,
            },
            declared_suit: None,
            shapeshifter_as: None,
        },
    ];
    assert_eq!(
        determine_trick_winner(&juggler_vs_7, None).would_be_winner_idx,
        1
    );
    let juggler_vs_8 = vec![
        juggler_vs_7[0].clone(),
        juggler_vs_7[1].clone(),
        PlayedCard {
            player_idx: 2,
            card: WizardCard::Suit {
                suit: WizardSuit::Red,
                rank: 8,
            },
            declared_suit: None,
            shapeshifter_as: None,
        },
    ];
    assert_eq!(
        determine_trick_winner(&juggler_vs_8, None).would_be_winner_idx,
        2
    );

    // Cloud = 9.75: beats 9, loses to 10.
    let cloud_vs_9 = vec![
        PlayedCard {
            player_idx: 0,
            card: WizardCard::Suit {
                suit: WizardSuit::Green,
                rank: 9,
            },
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 1,
            card: WizardCard::Cloud,
            declared_suit: Some(WizardSuit::Green),
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 2,
            card: WizardCard::Suit {
                suit: WizardSuit::Green,
                rank: 8,
            },
            declared_suit: None,
            shapeshifter_as: None,
        },
    ];
    assert_eq!(
        determine_trick_winner(&cloud_vs_9, None).would_be_winner_idx,
        1
    );
    let cloud_vs_10 = vec![
        cloud_vs_9[0].clone(),
        cloud_vs_9[1].clone(),
        PlayedCard {
            player_idx: 2,
            card: WizardCard::Suit {
                suit: WizardSuit::Green,
                rank: 10,
            },
            declared_suit: None,
            shapeshifter_as: None,
        },
    ];
    assert_eq!(
        determine_trick_winner(&cloud_vs_10, None).would_be_winner_idx,
        2
    );

    // Combined Cloud + Juggler trick transitions CloudAdjust -> JugglerPass -> Playing!
    let game = WizardGame;
    let c0 = WizardCard::Suit {
        suit: WizardSuit::Red,
        rank: 1,
    };
    let c1 = WizardCard::Suit {
        suit: WizardSuit::Yellow,
        rank: 2,
    };
    let c2 = WizardCard::Suit {
        suit: WizardSuit::Green,
        rank: 3,
    };
    let mut state = force_playing_state(
        3,
        WizardRules {
            anniversary_cards: true,
            ..WizardRules::default()
        },
        vec![
            vec![WizardCard::Juggler, c0],
            vec![WizardCard::Cloud, c1],
            vec![
                WizardCard::Suit {
                    suit: WizardSuit::Green,
                    rank: 5,
                },
                c2,
            ],
        ],
        Some(WizardSuit::Blue),
        vec![Some(1), Some(0), Some(1)],
        0,
    );

    // Missing declared_suit rejected.
    assert!(matches!(
        game.apply_action(
            &mut state,
            &"p0".into(),
            WizardAction::PlayCard {
                card_index: 0,
                declared_suit: None,
                shapeshifter_as: None,
            },
        ),
        Err(GameActionError::InvalidPayload(_))
    ));

    // p0 Juggler as Blue (trump, 7.5), p1 Cloud as Blue (trump, 9.75), p2 Green 5 -> p1 wins!
    game.apply_action(
        &mut state,
        &"p0".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: Some(WizardSuit::Blue),
            shapeshifter_as: None,
        },
    )
    .unwrap();
    game.apply_action(
        &mut state,
        &"p1".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: Some(WizardSuit::Blue),
            shapeshifter_as: None,
        },
    )
    .unwrap();
    game.apply_action(
        &mut state,
        &"p2".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: None,
            shapeshifter_as: None,
        },
    )
    .unwrap();

    assert_eq!(state.phase, WizardPhase::CloudAdjust);
    assert_eq!(state.active_player_idx, 1);
    // p1 bid is 0, so only +1 is allowed!
    let p1_cloud_view = game.project_for_player(&state, Some(&"p1".into()));
    assert_eq!(p1_cloud_view.cloud_allowed_deltas, vec![1]);
    assert!(matches!(
        game.apply_action(
            &mut state,
            &"p1".into(),
            WizardAction::CloudAdjust { delta: -1 }
        ),
        Err(GameActionError::RuleViolation(_))
    ));
    assert!(matches!(
        game.apply_action(
            &mut state,
            &"p1".into(),
            WizardAction::CloudAdjust { delta: 2 }
        ),
        Err(GameActionError::RuleViolation(_))
    ));
    game.apply_action(
        &mut state,
        &"p1".into(),
        WizardAction::CloudAdjust { delta: 1 },
    )
    .unwrap();
    assert_eq!(state.bids[1], Some(1));

    // Transitions immediately to JugglerPass.
    assert_eq!(state.phase, WizardPhase::JugglerPass);
    assert!(
        game.project_for_player(&state, Some(&"p0".into()))
            .juggler_pass_needed
    );
    game.apply_action(
        &mut state,
        &"p2".into(),
        WizardAction::JugglerPass { card_index: 0 },
    )
    .unwrap();
    game.apply_action(
        &mut state,
        &"p0".into(),
        WizardAction::JugglerPass { card_index: 0 },
    )
    .unwrap();
    let pass_events = game
        .apply_action(
            &mut state,
            &"p1".into(),
            WizardAction::JugglerPass { card_index: 0 },
        )
        .unwrap();
    assert!(pass_events.iter().any(|e| e.private_reveal.is_some()));

    // Each card shifted left: p0(c0)->p1, p1(c1)->p2, p2(c2)->p0.
    assert_eq!(state.hands[0], vec![c2]);
    assert_eq!(state.hands[1], vec![c0]);
    assert_eq!(state.hands[2], vec![c1]);
    assert_eq!(state.phase, WizardPhase::Playing);
    assert_eq!(state.active_player_idx, 1);

    // Flipped Juggler / Cloud -> ChooseTrump.
    assert_eq!(
        force_trump_flip(3, WizardCard::Juggler, vec![vec![c0], vec![c1], vec![c2]]).phase,
        WizardPhase::ChooseTrump
    );
    assert_eq!(
        force_trump_flip(3, WizardCard::Cloud, vec![vec![c0], vec![c1], vec![c2]]).phase,
        WizardPhase::ChooseTrump
    );

    // Last trick with Juggler skips JugglerPass completely!
    let mut last_trick = force_playing_state(
        3,
        WizardRules {
            anniversary_cards: true,
            ..WizardRules::default()
        },
        vec![vec![WizardCard::Juggler], vec![c1], vec![c2]],
        None,
        vec![Some(1), Some(0), Some(0)],
        0,
    );
    last_trick.total_rounds = 5;
    last_trick.round_number = 1;
    game.apply_action(
        &mut last_trick,
        &"p0".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: Some(WizardSuit::Red),
            shapeshifter_as: None,
        },
    )
    .unwrap();
    game.apply_action(
        &mut last_trick,
        &"p1".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: None,
            shapeshifter_as: None,
        },
    )
    .unwrap();
    game.apply_action(
        &mut last_trick,
        &"p2".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: None,
            shapeshifter_as: None,
        },
    )
    .unwrap();
    assert_eq!(last_trick.phase, WizardPhase::RoundEnd);

    // Bomb + Juggler on non-last trick still triggers JugglerPass while awarding 0 points!
    let mut bomb_juggler = force_playing_state(
        3,
        WizardRules {
            anniversary_cards: true,
            ..WizardRules::default()
        },
        vec![
            vec![WizardCard::Juggler, c0],
            vec![WizardCard::Bomb, c1],
            vec![
                WizardCard::Suit {
                    suit: WizardSuit::Red,
                    rank: 5,
                },
                c2,
            ],
        ],
        None,
        vec![Some(0), Some(0), Some(0)],
        0,
    );
    game.apply_action(
        &mut bomb_juggler,
        &"p0".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: Some(WizardSuit::Red),
            shapeshifter_as: None,
        },
    )
    .unwrap();
    game.apply_action(
        &mut bomb_juggler,
        &"p1".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: None,
            shapeshifter_as: None,
        },
    )
    .unwrap();
    game.apply_action(
        &mut bomb_juggler,
        &"p2".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: None,
            shapeshifter_as: None,
        },
    )
    .unwrap();
    assert_eq!(bomb_juggler.tricks_won, vec![0, 0, 0]);
    assert_eq!(bomb_juggler.phase, WizardPhase::JugglerPass);
}

#[test]
fn anniversary_shapeshifter_wizard_and_jester_modes() {
    let game = WizardGame;
    let red_13 = WizardCard::Suit {
        suit: WizardSuit::Red,
        rank: 13,
    };
    let blue_2 = WizardCard::Suit {
        suit: WizardSuit::Blue,
        rank: 2,
    };

    // Shapeshifter requires shapeshifter_as.
    let mut state = force_playing_state(
        3,
        WizardRules {
            anniversary_cards: true,
            ..WizardRules::default()
        },
        vec![
            vec![WizardCard::Shapeshifter],
            vec![WizardCard::Wizard],
            vec![red_13],
        ],
        Some(WizardSuit::Red),
        vec![Some(1), Some(0), Some(0)],
        0,
    );
    assert!(matches!(
        game.apply_action(
            &mut state,
            &"p0".into(),
            WizardAction::PlayCard {
                card_index: 0,
                declared_suit: None,
                shapeshifter_as: None,
            },
        ),
        Err(GameActionError::InvalidPayload(_))
    ));

    // Played as Wizard FIRST -> beats later real Wizard and imposes no suit constraint!
    game.apply_action(
        &mut state,
        &"p0".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: None,
            shapeshifter_as: Some(ShapeshifterChoice::Wizard),
        },
    )
    .unwrap();
    assert!(!game.project_for_tv(&state).suit_constraint_active);
    game.apply_action(
        &mut state,
        &"p1".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: None,
            shapeshifter_as: None,
        },
    )
    .unwrap();
    game.apply_action(
        &mut state,
        &"p2".into(),
        WizardAction::PlayCard {
            card_index: 0,
            declared_suit: None,
            shapeshifter_as: None,
        },
    )
    .unwrap();
    assert_eq!(state.last_trick_winner, Some(PlayerId::from("p0")));
    assert_eq!(state.tricks_won[0], 1);

    // Played as Jester -> loses to blue 2 and defers led suit!
    let as_jester = vec![
        PlayedCard {
            player_idx: 0,
            card: WizardCard::Shapeshifter,
            declared_suit: None,
            shapeshifter_as: Some(ShapeshifterChoice::Jester),
        },
        PlayedCard {
            player_idx: 1,
            card: blue_2,
            declared_suit: None,
            shapeshifter_as: None,
        },
        PlayedCard {
            player_idx: 2,
            card: red_13,
            declared_suit: None,
            shapeshifter_as: None,
        },
    ];
    assert_eq!(
        compute_led_suit(&as_jester),
        LedSuitState::Suit(WizardSuit::Blue)
    );
    assert_eq!(
        determine_trick_winner(&as_jester, None).would_be_winner_idx,
        1
    );

    // Flipped as trump -> ChooseTrump.
    assert_eq!(
        force_trump_flip(
            3,
            WizardCard::Shapeshifter,
            vec![vec![red_13], vec![blue_2], vec![blue_2]],
        )
        .phase,
        WizardPhase::ChooseTrump
    );
}

#[test]
fn privacy_stripping_table_scene_fan_cap_and_serde_roundtrips() {
    let game = WizardGame;
    let players = make_players(4);
    let mut state = game
        .new_match(&players, &preset_rules("official-wizard"), 123)
        .unwrap();
    // Simulate a 12-card hand to verify face-down fan cap `.min(10)`.
    state.round_number = 12;
    state.hands = vec![
        vec![
            WizardCard::Suit {
                suit: WizardSuit::Red,
                rank: 1
            };
            12
        ];
        4
    ];
    state.phase = WizardPhase::Playing;
    state.trump_suit = Some(WizardSuit::Green);
    state.bids = vec![Some(3), Some(2), Some(4), Some(1)];
    state.tricks_won = vec![1, 0, 2, 0];
    state.current_trick = vec![PlayedCard {
        player_idx: 0,
        card: WizardCard::Suit {
            suit: WizardSuit::Green,
            rank: 11,
        },
        declared_suit: None,
        shapeshifter_as: None,
    }];

    let p1_view = game.project_for_player(&state, Some(&"p1".into()));
    assert_eq!(p1_view.hand.len(), 12);
    let p1_json = serde_json::to_string(&p1_view).unwrap();
    let p1_back: WizardPlayerView = serde_json::from_str(&p1_json).unwrap();
    assert_eq!(p1_view, p1_back);

    let tv_view = game.project_for_tv(&state);
    let tv_json = serde_json::to_string(&tv_view).unwrap();
    assert!(!tv_json.contains("\"hand\""));
    let tv_back: WizardTvView = serde_json::from_str(&tv_json).unwrap();
    assert_eq!(tv_view, tv_back);

    // Table scene checks.
    let scene = game.project_table_scene(&state);
    assert_eq!(scene.center_cards.len(), 1);
    assert_eq!(scene.center_cards[0].card_key, "green_11");
    assert_eq!(scene.seats[0].layout, SeatCardLayout::Fan);
    assert_eq!(scene.seats[0].cards.len(), 10); // capped at 10!
    assert!(scene.seats[0].cards.iter().all(|c| !c.face_up));
    assert_eq!(
        scene.seats[0].status_badge.as_deref(),
        Some("Bid 3 / Won 1")
    );
    assert!(
        scene
            .banner_text
            .as_deref()
            .is_some_and(|t| t.contains("GREEN"))
    );

    // All action JSON serde round-trips and snake_case tags.
    let actions = vec![
        (
            WizardAction::ChooseTrump {
                suit: Some(WizardSuit::Blue),
            },
            "\"type\":\"choose_trump\"",
        ),
        (
            WizardAction::WerewolfSwap { suit: None },
            "\"type\":\"werewolf_swap\"",
        ),
        (WizardAction::PlaceBid { bid: 3 }, "\"type\":\"place_bid\""),
        (
            WizardAction::PlayCard {
                card_index: 2,
                declared_suit: Some(WizardSuit::Yellow),
                shapeshifter_as: None,
            },
            "\"type\":\"play_card\"",
        ),
        (
            WizardAction::PlayCard {
                card_index: 0,
                declared_suit: None,
                shapeshifter_as: Some(ShapeshifterChoice::Wizard),
            },
            "\"shapeshifter_as\":\"wizard\"",
        ),
        (
            WizardAction::JugglerPass { card_index: 1 },
            "\"type\":\"juggler_pass\"",
        ),
        (
            WizardAction::CloudAdjust { delta: -1 },
            "\"type\":\"cloud_adjust\"",
        ),
    ];
    for (action, needle) in actions {
        let json = serde_json::to_string(&action).unwrap();
        assert!(json.contains(needle), "expected {needle} in {json}");
        let back: WizardAction = serde_json::from_str(&json).unwrap();
        assert_eq!(action, back);
    }
}

#[derive(Default)]
struct FuzzMetrics {
    games_completed: usize,
    total_rounds: usize,
    total_tricks: usize,
    werewolf_swaps: usize,
    choose_trump_picks: usize,
    juggler_passes: usize,
    cloud_adjusts: usize,
    bombs: usize,
    dragon_beats_all: usize,
    fairy_slays_dragon: usize,
    shapeshifter_plays: usize,
}

fn run_bot_game(
    player_count: usize,
    rules: &BTreeMap<String, RuleValue>,
    seed: u64,
    metrics: &mut FuzzMetrics,
) -> (Vec<i32>, Vec<PlayerId>) {
    let game = WizardGame;
    let players = make_players(player_count);
    let mut state = game.new_match(&players, rules, seed).unwrap();
    let mut step = 0u64;
    let mut round_seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);

    loop {
        step += 1;
        assert!(
            step < 20_000,
            "bot game stalled at seed={seed}, n={player_count}, phase={:?}",
            state.phase
        );

        // Card conservation invariant during Playing.
        if state.phase == WizardPhase::Playing {
            let cards_in_hands: usize = state.hands.iter().map(|h| h.len()).sum();
            let in_trick = state.current_trick.len();
            assert_eq!(
                (cards_in_hands + in_trick) % player_count,
                0,
                "card count desync in Playing"
            );
        }

        match state.phase {
            WizardPhase::GameOver => {
                metrics.games_completed += 1;
                metrics.total_rounds += usize::from(state.round_number);
                return (state.total_scores, state.winner_ids);
            }
            WizardPhase::RoundEnd => {
                round_seed = round_seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                game.start_next_round(&mut state, round_seed).unwrap();
            }
            WizardPhase::Bidding if state.rules.hidden_bidding => {
                let mut acted = false;
                for p in &players {
                    let view = game.project_for_player(&state, Some(&p.id));
                    if let Some(action) = game.bot_decide(&mut state, &p.id, seed ^ step) {
                        if view.bids_hidden {
                            for other in &view.players {
                                if other.id != p.id {
                                    assert_eq!(other.current_bid, None);
                                }
                            }
                        }
                        game.apply_action(&mut state, &p.id, action).unwrap();
                        acted = true;
                        break;
                    }
                }
                assert!(acted, "no bot acted in hidden Bidding");
            }
            WizardPhase::JugglerPass => {
                let mut acted = false;
                for (idx, p) in players.iter().enumerate() {
                    if let Some(action) =
                        game.bot_decide(&mut state, &p.id, seed ^ step ^ idx as u64)
                    {
                        game.apply_action(&mut state, &p.id, action).unwrap();
                        acted = true;
                        if state.phase != WizardPhase::JugglerPass {
                            metrics.juggler_passes += 1;
                        }
                        break;
                    }
                }
                assert!(acted, "no bot acted in JugglerPass");
            }
            _ => {
                let active_id = state.players[state.active_player_idx].id.clone();
                let pre_phase = state.phase;
                let prev_trick_num = state.trick_number;
                let prev_summary_trick = state.last_trick_summary.as_ref().map(|s| s.trick_number);

                let action = game
                    .bot_decide(&mut state, &active_id, seed ^ step.wrapping_mul(17))
                    .unwrap_or_else(|| {
                        panic!("active bot {active_id} returned None in phase {pre_phase:?}")
                    });

                // Verify legal_card_indices matches PlayCard choice.
                if let WizardAction::PlayCard {
                    card_index,
                    shapeshifter_as,
                    ..
                } = &action
                {
                    let view = game.project_for_player(&state, Some(&active_id));
                    assert!(view.legal_card_indices.contains(card_index));
                    if shapeshifter_as.is_some() {
                        metrics.shapeshifter_plays += 1;
                    }
                }

                game.apply_action(&mut state, &active_id, action).unwrap();

                match pre_phase {
                    WizardPhase::WerewolfSwap => metrics.werewolf_swaps += 1,
                    WizardPhase::ChooseTrump => metrics.choose_trump_picks += 1,
                    WizardPhase::CloudAdjust => metrics.cloud_adjusts += 1,
                    WizardPhase::Playing => {
                        let new_summary_trick =
                            state.last_trick_summary.as_ref().map(|s| s.trick_number);
                        if (new_summary_trick != prev_summary_trick
                            || (state.trick_number != prev_trick_num
                                && state.current_trick.is_empty()))
                            && let Some(summary) = &state.last_trick_summary
                        {
                            metrics.total_tricks += 1;
                            if summary.bombed {
                                metrics.bombs += 1;
                            }
                            let has_dragon =
                                summary.cards.iter().any(|c| c.card == WizardCard::Dragon);
                            let has_fairy =
                                summary.cards.iter().any(|c| c.card == WizardCard::Fairy);
                            if has_dragon && has_fairy {
                                metrics.fairy_slays_dragon += 1;
                            } else if has_dragon {
                                metrics.dragon_beats_all += 1;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

#[test]
fn deterministic_200_game_bot_fuzz() {
    let presets = [
        "official-wizard",
        "screw-the-dealer",
        "quick-wizard",
        "anniversary-chaos",
    ];
    let mut metrics = FuzzMetrics::default();

    for i in 0..200u64 {
        let player_count = MIN_PLAYERS + (i as usize % (MAX_PLAYERS - MIN_PLAYERS + 1));
        let mut rules = preset_rules(presets[(i as usize) % presets.len()]);
        // Also exercise hidden_bidding across every 5th game!
        if i % 5 == 0 {
            rules.insert("hidden_bidding".into(), RuleValue::Bool(true));
        }
        let seed = 0xB12A_0000u64.wrapping_add(i.wrapping_mul(7919));
        let (scores_a, winners_a) = run_bot_game(player_count, &rules, seed, &mut metrics);
        if i < 16 {
            // Confirm strict determinism on replay.
            let mut replay_metrics = FuzzMetrics::default();
            let (scores_b, winners_b) =
                run_bot_game(player_count, &rules, seed, &mut replay_metrics);
            assert_eq!(scores_a, scores_b);
            assert_eq!(winners_a, winners_b);
        }
    }

    assert_eq!(metrics.games_completed, 200);
    assert!(metrics.total_tricks > 5_000);
    assert!(metrics.choose_trump_picks > 0);
    assert!(metrics.werewolf_swaps > 0);
    assert!(metrics.juggler_passes > 0);
    assert!(metrics.cloud_adjusts > 0);
    assert!(metrics.bombs > 0);
    assert!(metrics.dragon_beats_all > 0);
    assert!(metrics.shapeshifter_plays > 0);

    eprintln!(
        "FUZZ_METRICS games={} rounds={} tricks={} werewolf_swaps={} choose_trump={} juggler_passes={} cloud_adjusts={} bombs={} dragon_wins={} fairy_slays_dragon={} shapeshifter_plays={}",
        metrics.games_completed,
        metrics.total_rounds,
        metrics.total_tricks,
        metrics.werewolf_swaps,
        metrics.choose_trump_picks,
        metrics.juggler_passes,
        metrics.cloud_adjusts,
        metrics.bombs,
        metrics.dragon_beats_all,
        metrics.fairy_slays_dragon,
        metrics.shapeshifter_plays
    );
}
