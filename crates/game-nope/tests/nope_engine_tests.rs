use game_nope::{
    ActiveRequirement, GAME_ID, NopeAction, NopeCard, NopeCardKind, NopeColor, NopeGame, NopePhase,
    NopePlayerView, NopeRules, NopeState, NopeTvView, build_deck, build_standard_deck,
    built_in_presets, current_requirement, underlying_card_if_invisible,
};
use platform_core::{
    AvatarId, GameActionError, GameModule, PlayerId, PlayerInfo, PlayerRole, RuleValue,
    SeatCardLayout, SfxCue,
};
use std::collections::{BTreeMap, BTreeSet};

fn make_players(count: usize) -> Vec<PlayerInfo> {
    (0..count)
        .map(|i| PlayerInfo {
            id: PlayerId(format!("p{i}")),
            name: format!("Player {i}"),
            avatar: AvatarId::default(),
            avatar_profile: platform_core::PlayerAvatar::default(),
            is_host: i == 0,
            is_bot: true,
            connected: true,
            role: PlayerRole::Player,
        })
        .collect()
}

fn preset_rules(id: &str) -> BTreeMap<String, RuleValue> {
    built_in_presets()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap_or_else(|| panic!("missing preset {id}"))
        .values
}

fn total_cards(state: &NopeState) -> usize {
    state.deck.len() + state.discard.len() + state.hands.iter().map(Vec::len).sum::<usize>()
}

#[test]
fn descriptor_and_deck_composition_match_official_104_cards() {
    let game = NopeGame;
    let desc = game.descriptor();
    assert_eq!(desc.id, GAME_ID);
    assert_eq!(desc.min_players, 2);
    assert_eq!(desc.max_players, 6);
    assert_eq!(desc.built_in_presets.len(), 3);

    // 37 unique card keys: back + 12 single + 18 dual + reset + 4 invisible + nominate.
    assert_eq!(desc.card_keys.len(), 37);
    let unique_keys: BTreeSet<&str> = desc.card_keys.iter().map(|k| k.key.as_str()).collect();
    assert_eq!(unique_keys.len(), 37);
    assert!(unique_keys.contains("back"));
    assert!(unique_keys.contains("act_reset"));
    assert!(unique_keys.contains("act_nominate"));
    for c in NopeColor::ALL {
        assert!(unique_keys.contains(format!("act_invisible_{}", c.as_str()).as_str()));
        for cnt in 1..=3 {
            assert!(unique_keys.contains(format!("c_{}_{}", c.as_str(), cnt).as_str()));
        }
    }
    for (a, b) in NopeColor::PAIRS {
        for cnt in 1..=3 {
            assert!(
                unique_keys.contains(format!("d_{}_{}_{}", a.as_str(), b.as_str(), cnt).as_str())
            );
        }
    }

    // Standard deck: 104 cards (92 number/color + 12 action).
    let deck = build_standard_deck();
    assert_eq!(deck.len(), 104);

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut single_total = 0;
    let mut dual_total = 0;
    let mut reset_total = 0;
    let mut invis_total = 0;
    let mut nominate_total = 0;

    for card in &deck {
        assert!(
            unique_keys.contains(card.card_key.as_str()),
            "card key '{}' missing from descriptor",
            card.card_key
        );
        *counts.entry(card.card_key.clone()).or_default() += 1;
        match card.kind {
            NopeCardKind::Single { .. } => single_total += 1,
            NopeCardKind::Dual { .. } => dual_total += 1,
            NopeCardKind::Reset => reset_total += 1,
            NopeCardKind::Invisible { .. } => invis_total += 1,
            NopeCardKind::Nominate => nominate_total += 1,
        }
    }

    assert_eq!(single_total, 32);
    assert_eq!(dual_total, 60);
    assert_eq!(single_total + dual_total, 92);
    assert_eq!(reset_total, 4);
    assert_eq!(invis_total, 4);
    assert_eq!(nominate_total, 4);
    assert_eq!(reset_total + invis_total + nominate_total, 12);

    for c in NopeColor::ALL {
        assert_eq!(counts[&format!("c_{}_1", c.as_str())], 3);
        assert_eq!(counts[&format!("c_{}_2", c.as_str())], 3);
        assert_eq!(counts[&format!("c_{}_3", c.as_str())], 2);
        assert_eq!(counts[&format!("act_invisible_{}", c.as_str())], 1);
    }
    for (a, b) in NopeColor::PAIRS {
        assert_eq!(counts[&format!("d_{}_{}_1", a.as_str(), b.as_str())], 4);
        assert_eq!(counts[&format!("d_{}_{}_2", a.as_str(), b.as_str())], 4);
        assert_eq!(counts[&format!("d_{}_{}_3", a.as_str(), b.as_str())], 2);
    }
    assert_eq!(counts["act_reset"], 4);
    assert_eq!(counts["act_nominate"], 4);

    // Kids/Basic deck: 92 cards, zero action cards.
    let kids = build_deck(false);
    assert_eq!(kids.len(), 92);
    assert!(kids.iter().all(|c| !c.is_action()));
}

#[test]
fn rules_validation_and_player_count_bounds() {
    let game = NopeGame;
    for preset in built_in_presets() {
        assert!(game.validate_rules(&preset.values).is_ok());
    }

    assert!(
        game.new_match(&make_players(1), &NopeRules::default().to_map(), 1)
            .is_err()
    );
    assert!(
        game.new_match(&make_players(7), &NopeRules::default().to_map(), 1)
            .is_err()
    );

    let mut bad = NopeRules::default().to_map();
    bad.insert("starting_hand_size".into(), RuleValue::Int(4));
    assert!(game.validate_rules(&bad).is_err());

    let mut bad = NopeRules::default().to_map();
    bad.insert("starting_hand_size".into(), RuleValue::Int(11));
    assert!(game.validate_rules(&bad).is_err());

    let mut bad = NopeRules::default().to_map();
    bad.insert("rounds_to_win".into(), RuleValue::Int(0));
    assert!(game.validate_rules(&bad).is_err());

    let mut bad = NopeRules::default().to_map();
    bad.insert("rounds_to_win".into(), RuleValue::Int(6));
    assert!(game.validate_rules(&bad).is_err());

    let mut bad = NopeRules::default().to_map();
    bad.remove("action_cards_enabled");
    assert!(game.validate_rules(&bad).is_err());

    let mut bad = NopeRules::default().to_map();
    bad.insert("two_player_double_draw".into(), RuleValue::Int(1));
    assert!(game.validate_rules(&bad).is_err());
}

#[test]
fn color_matching_no_mix_rule_and_play_order_matter() {
    let game = NopeGame;
    let players = make_players(3);
    let mut state = game
        .new_match(&players, &NopeRules::default().to_map(), 42)
        .unwrap();

    // Require 2 RED or BLUE.
    state.discard = vec![NopeCard::dual(NopeColor::Red, NopeColor::Blue, 2)];
    state.hands[0] = vec![
        NopeCard::single(NopeColor::Red, 1),
        NopeCard::single(NopeColor::Blue, 1),
        NopeCard::dual(NopeColor::Red, NopeColor::Green, 2),
        NopeCard::dual(NopeColor::Blue, NopeColor::Green, 1),
        NopeCard::reset(),
        NopeCard::invisible(NopeColor::Red),
    ];
    let p0 = players[0].id.clone();
    let p1 = players[1].id.clone();

    // Wrong player rejected.
    assert_eq!(
        game.apply_action(
            &mut state,
            &p1,
            NopeAction::PlaySet {
                card_indices: vec![0, 2]
            }
        ),
        Err(GameActionError::NotYourTurn)
    );

    // Mixing RED and BLUE rejected.
    assert!(matches!(
        game.apply_action(
            &mut state,
            &p0,
            NopeAction::PlaySet {
                card_indices: vec![0, 1]
            }
        ),
        Err(GameActionError::RuleViolation(_))
    ));

    // Sharing GREEN (not in RED or BLUE) rejected.
    assert!(matches!(
        game.apply_action(
            &mut state,
            &p0,
            NopeAction::PlaySet {
                card_indices: vec![2, 3]
            }
        ),
        Err(GameActionError::RuleViolation(_))
    ));

    // Multicolor Reset inside color set rejected.
    assert!(matches!(
        game.apply_action(
            &mut state,
            &p0,
            NopeAction::PlaySet {
                card_indices: vec![0, 4]
            }
        ),
        Err(GameActionError::RuleViolation(_))
    ));

    // Duplicate index, empty set, out-of-bounds, wrong count rejected.
    assert!(matches!(
        game.apply_action(
            &mut state,
            &p0,
            NopeAction::PlaySet {
                card_indices: vec![]
            }
        ),
        Err(GameActionError::InvalidPayload(_))
    ));
    assert!(matches!(
        game.apply_action(
            &mut state,
            &p0,
            NopeAction::PlaySet {
                card_indices: vec![0, 0]
            }
        ),
        Err(GameActionError::InvalidPayload(_))
    ));
    assert!(matches!(
        game.apply_action(
            &mut state,
            &p0,
            NopeAction::PlaySet {
                card_indices: vec![0, 99]
            }
        ),
        Err(GameActionError::InvalidTarget(_))
    ));
    assert!(matches!(
        game.apply_action(
            &mut state,
            &p0,
            NopeAction::PlaySet {
                card_indices: vec![0]
            }
        ),
        Err(GameActionError::RuleViolation(_))
    ));

    // Valid: [Single(Red,1), Dual(Red,Green,2)] -> Dual(Red,Green,2) is LAST so becomes top!
    game.apply_action(
        &mut state,
        &p0,
        NopeAction::PlaySet {
            card_indices: vec![0, 2],
        },
    )
    .unwrap();
    let req = current_requirement(&state);
    assert_eq!(req.colors, vec![NopeColor::Red, NopeColor::Green]);
    assert_eq!(req.count, 2);
    assert_eq!(req.badge_text, "Play 2 RED or GREEN");
    assert_eq!(state.discard.last().unwrap().card_key, "d_red_green_2");

    // Reverse order test: [Invisible(Red), Single(Red,3)] -> Single(Red,3) becomes top.
    state.hands[1] = vec![
        NopeCard::invisible(NopeColor::Red),
        NopeCard::single(NopeColor::Red, 3),
        NopeCard::single(NopeColor::Yellow, 1),
    ];
    game.apply_action(
        &mut state,
        &p1,
        NopeAction::PlaySet {
            card_indices: vec![0, 1],
        },
    )
    .unwrap();
    let req = current_requirement(&state);
    assert_eq!(req.colors, vec![NopeColor::Red]);
    assert_eq!(req.count, 3);
    assert_eq!(req.badge_text, "Play 3 RED");
    assert_eq!(state.discard.last().unwrap().card_key, "c_red_3");

    // Invisible placed LAST inside a set -> skips Invisible and uses card underneath it in set.
    let p2 = players[2].id.clone();
    state.hands[2] = vec![
        NopeCard::single(NopeColor::Red, 1),
        NopeCard::single(NopeColor::Red, 2),
        NopeCard::invisible(NopeColor::Red),
        NopeCard::single(NopeColor::Blue, 1),
    ];
    game.apply_action(
        &mut state,
        &p2,
        NopeAction::PlaySet {
            card_indices: vec![0, 1, 2],
        },
    )
    .unwrap();
    assert_eq!(state.discard.last().unwrap().card_key, "act_invisible_red");
    let req = current_requirement(&state);
    assert_eq!(req.colors, vec![NopeColor::Red]);
    assert_eq!(req.count, 2);
    assert_eq!(
        underlying_card_if_invisible(&state).unwrap().card_key,
        "c_red_2"
    );
}

#[test]
fn reset_action_allows_any_single_card_next() {
    let game = NopeGame;
    let players = make_players(2);
    let mut state = game
        .new_match(&players, &NopeRules::default().to_map(), 7)
        .unwrap();

    state.discard = vec![NopeCard::single(NopeColor::Green, 3)];
    state.hands[0] = vec![NopeCard::reset(), NopeCard::single(NopeColor::Yellow, 1)];
    state.hands[1] = vec![
        NopeCard::nominate(),
        NopeCard::single(NopeColor::Blue, 2),
        NopeCard::single(NopeColor::Blue, 1),
    ];

    let events = game
        .apply_action(
            &mut state,
            &players[0].id,
            NopeAction::PlayAction {
                card_index: 0,
                nominate_target: None,
                nominate_color: None,
                nominate_count: None,
            },
        )
        .unwrap();
    assert_eq!(events[0].sfx, SfxCue::AbilityTrigger);
    assert!(current_requirement(&state).any_single);
    assert_eq!(current_requirement(&state).badge_text, "Play ANY 1 card");

    // 2 cards after Reset rejected.
    assert!(matches!(
        game.apply_action(
            &mut state,
            &players[1].id,
            NopeAction::PlaySet {
                card_indices: vec![1, 2]
            }
        ),
        Err(GameActionError::RuleViolation(_))
    ));

    // Nominate via PlaySet rejected (must use PlayAction with target/color/count).
    assert!(matches!(
        game.apply_action(
            &mut state,
            &players[1].id,
            NopeAction::PlaySet {
                card_indices: vec![0]
            }
        ),
        Err(GameActionError::RuleViolation(_))
    ));

    // Single number card succeeds via PlaySet.
    game.apply_action(
        &mut state,
        &players[1].id,
        NopeAction::PlaySet {
            card_indices: vec![1],
        },
    )
    .unwrap();
    assert_eq!(current_requirement(&state).colors, vec![NopeColor::Blue]);
    assert_eq!(current_requirement(&state).count, 2);
}

#[test]
fn invisible_looks_underneath_handles_first_card_stacks_and_reshuffle() {
    let game = NopeGame;
    let players = make_players(3);
    let mut state = game
        .new_match(&players, &NopeRules::default().to_map(), 99)
        .unwrap();

    // First card of round is Invisible(Green) -> match 1 GREEN.
    state.discard = vec![NopeCard::invisible(NopeColor::Green)];
    let req = current_requirement(&state);
    assert_eq!(req.colors, vec![NopeColor::Green]);
    assert_eq!(req.count, 1);
    assert!(underlying_card_if_invisible(&state).is_none());

    // Stacked Invisible cards over dual card.
    state.discard = vec![
        NopeCard::single(NopeColor::Yellow, 1),
        NopeCard::dual(NopeColor::Red, NopeColor::Blue, 3),
        NopeCard::invisible(NopeColor::Red),
    ];
    state.hands[0] = vec![
        NopeCard::invisible(NopeColor::Blue),
        NopeCard::invisible(NopeColor::Yellow),
        NopeCard::single(NopeColor::Yellow, 2),
    ];
    // Wrong color Invisible rejected.
    assert!(matches!(
        game.apply_action(
            &mut state,
            &players[0].id,
            NopeAction::PlayAction {
                card_index: 1,
                nominate_target: None,
                nominate_color: None,
                nominate_count: None,
            }
        ),
        Err(GameActionError::RuleViolation(_))
    ));
    // Matching Blue Invisible succeeds and skips BOTH Invisible cards to d_red_blue_3.
    game.apply_action(
        &mut state,
        &players[0].id,
        NopeAction::PlayAction {
            card_index: 0,
            nominate_target: None,
            nominate_color: None,
            nominate_count: None,
        },
    )
    .unwrap();
    let req = current_requirement(&state);
    assert_eq!(req.colors, vec![NopeColor::Red, NopeColor::Blue]);
    assert_eq!(req.count, 3);
    assert_eq!(
        underlying_card_if_invisible(&state).unwrap().card_key,
        "d_red_blue_3"
    );

    // Table scene shows underlying card in center_cards when top is Invisible.
    let scene = game.project_table_scene(&state);
    assert_eq!(scene.discard_top.unwrap().card_key, "act_invisible_blue");
    assert_eq!(scene.center_cards.len(), 1);
    assert_eq!(scene.center_cards[0].card_key, "d_red_blue_3");

    // Reshuffle must keep d_red_blue_3 and both Invisible cards, recycling only c_yellow_1!
    state.deck.clear();
    state.hands[1] = vec![NopeCard::single(NopeColor::Yellow, 2)];
    let before_discard_len = state.discard.len();
    assert_eq!(before_discard_len, 4);
    game.apply_action(&mut state, &players[1].id, NopeAction::DrawCard)
        .unwrap();
    assert_eq!(state.hands[1].len(), 2);
    assert_eq!(state.hands[1][1].card_key, "c_yellow_1");
    assert_eq!(state.discard.len(), 3);
    assert_eq!(state.discard[0].card_key, "d_red_blue_3");
    assert_eq!(state.discard[1].card_key, "act_invisible_red");
    assert_eq!(state.discard[2].card_key, "act_invisible_blue");
}

#[test]
fn nominate_redirects_turn_validates_params_and_preserves_through_invisible() {
    let game = NopeGame;
    let players = make_players(3);
    let mut state = game
        .new_match(&players, &NopeRules::default().to_map(), 12)
        .unwrap();

    state.discard = vec![NopeCard::single(NopeColor::Yellow, 1)];
    state.hands[0] = vec![NopeCard::nominate(), NopeCard::single(NopeColor::Yellow, 2)];
    state.hands[1] = vec![NopeCard::single(NopeColor::Green, 1)];
    state.hands[2] = vec![
        NopeCard::invisible(NopeColor::Red),
        NopeCard::single(NopeColor::Blue, 1),
    ];

    // Reject self, missing fields, and out-of-range counts.
    assert!(matches!(
        game.apply_action(
            &mut state,
            &players[0].id,
            NopeAction::PlayAction {
                card_index: 0,
                nominate_target: Some(players[0].id.clone()),
                nominate_color: Some(NopeColor::Red),
                nominate_count: Some(2),
            }
        ),
        Err(GameActionError::InvalidTarget(_))
    ));
    assert!(matches!(
        game.apply_action(
            &mut state,
            &players[0].id,
            NopeAction::PlayAction {
                card_index: 0,
                nominate_target: Some(players[2].id.clone()),
                nominate_color: Some(NopeColor::Red),
                nominate_count: Some(4),
            }
        ),
        Err(GameActionError::InvalidPayload(_))
    ));
    assert!(matches!(
        game.apply_action(
            &mut state,
            &players[0].id,
            NopeAction::PlayAction {
                card_index: 0,
                nominate_target: None,
                nominate_color: Some(NopeColor::Red),
                nominate_count: Some(2),
            }
        ),
        Err(GameActionError::InvalidPayload(_))
    ));

    // Nominate player 2 (skipping player 1!) for 2 RED.
    game.apply_action(
        &mut state,
        &players[0].id,
        NopeAction::PlayAction {
            card_index: 0,
            nominate_target: Some(players[2].id.clone()),
            nominate_color: Some(NopeColor::Red),
            nominate_count: Some(2),
        },
    )
    .unwrap();
    assert_eq!(state.active_player_idx, 2);
    assert_eq!(state.nominated_by.as_ref(), Some(&players[0].id));
    let req = current_requirement(&state);
    assert_eq!(req.colors, vec![NopeColor::Red]);
    assert_eq!(req.count, 2);

    // Player 2 plays Invisible(Red): requirement remains 2 RED for next player (Player 0).
    game.apply_action(
        &mut state,
        &players[2].id,
        NopeAction::PlayAction {
            card_index: 0,
            nominate_target: None,
            nominate_color: None,
            nominate_count: None,
        },
    )
    .unwrap();
    assert_eq!(state.active_player_idx, 0);
    let req = current_requirement(&state);
    assert_eq!(req.colors, vec![NopeColor::Red]);
    assert_eq!(req.count, 2);
    assert_eq!(state.nominated_by.as_ref(), Some(&players[0].id));

    // Cannot nominate an eliminated player.
    state.eliminated[1] = true;
    state.hands[0] = vec![NopeCard::nominate(), NopeCard::single(NopeColor::Green, 1)];
    assert!(matches!(
        game.apply_action(
            &mut state,
            &players[0].id,
            NopeAction::PlayAction {
                card_index: 0,
                nominate_target: Some(players[1].id.clone()),
                nominate_color: Some(NopeColor::Blue),
                nominate_count: Some(1),
            }
        ),
        Err(GameActionError::InvalidTarget(_))
    ));
}

#[test]
fn mandatory_play_after_draw_say_nope_and_empty_deck_stalemate_break() {
    let game = NopeGame;
    let players = make_players(2);
    let rules = NopeRules {
        two_player_double_draw: false,
        ..NopeRules::default()
    };
    let mut state = game.new_match(&players, &rules.to_map(), 55).unwrap();

    // Case 1: Drawing yields a playable card -> MUST play, SayNope rejected.
    state.discard = vec![NopeCard::single(NopeColor::Red, 1)];
    state.hands[0] = vec![NopeCard::single(NopeColor::Blue, 1)];
    state.hands[1] = vec![NopeCard::single(NopeColor::Green, 1)];
    state.deck = vec![NopeCard::single(NopeColor::Red, 2)];

    let view = game.project_for_player(&state, Some(&players[0].id));
    assert!(view.must_draw);
    assert!(!view.can_say_nope);
    assert!(!view.can_play_set);
    assert!(!view.can_play_action);

    assert!(matches!(
        game.apply_action(&mut state, &players[0].id, NopeAction::SayNope),
        Err(GameActionError::RuleViolation(_))
    ));

    game.apply_action(&mut state, &players[0].id, NopeAction::DrawCard)
        .unwrap();
    let view = game.project_for_player(&state, Some(&players[0].id));
    assert!(view.drew_this_turn);
    assert!(view.can_play_set);
    assert!(!view.must_draw);
    assert!(!view.can_say_nope);
    assert!(matches!(
        game.apply_action(&mut state, &players[0].id, NopeAction::SayNope),
        Err(GameActionError::RuleViolation(_))
    ));
    assert!(matches!(
        game.apply_action(&mut state, &players[0].id, NopeAction::DrawCard),
        Err(GameActionError::RuleViolation(_))
    ));

    // Mandatory play succeeds!
    game.apply_action(
        &mut state,
        &players[0].id,
        NopeAction::PlaySet {
            card_indices: vec![1],
        },
    )
    .unwrap();
    assert_eq!(state.active_player_idx, 1);

    // Case 2: Drawing yields a non-matching card -> SayNope allowed with NopeInterrupt.
    state.deck = vec![NopeCard::single(NopeColor::Yellow, 1)];
    game.apply_action(&mut state, &players[1].id, NopeAction::DrawCard)
        .unwrap();
    let view = game.project_for_player(&state, Some(&players[1].id));
    assert!(view.can_say_nope);
    assert!(!view.can_play_set);
    let events = game
        .apply_action(&mut state, &players[1].id, NopeAction::SayNope)
        .unwrap();
    assert_eq!(events[0].sfx, SfxCue::NopeInterrupt);
    assert_eq!(state.active_player_idx, 0);

    // Case 3: Empty draw piles -> SayNope allowed directly; full cycle triggers stalemate reset.
    state.deck.clear();
    state.discard = vec![NopeCard::single(NopeColor::Red, 3)];
    state.hands[0] = vec![NopeCard::single(NopeColor::Blue, 1)];
    state.hands[1] = vec![NopeCard::single(NopeColor::Green, 1)];

    let view = game.project_for_player(&state, Some(&players[0].id));
    assert!(!view.must_draw);
    assert!(view.can_say_nope);
    game.apply_action(&mut state, &players[0].id, NopeAction::SayNope)
        .unwrap();
    assert!(!current_requirement(&state).any_single);

    let events = game
        .apply_action(&mut state, &players[1].id, NopeAction::SayNope)
        .unwrap();
    assert!(events.iter().any(|e| e.sfx == SfxCue::NopeInterrupt));
    assert!(current_requirement(&state).any_single);
}

#[test]
fn two_player_default_hand_size_and_double_draw() {
    let game = NopeGame;
    let p2 = make_players(2);
    let state = game
        .new_match(&p2, &NopeRules::default().to_map(), 101)
        .unwrap();
    assert_eq!(state.hands[0].len(), 8);
    assert_eq!(state.hands[1].len(), 8);
    assert_eq!(total_cards(&state), 104);

    let tv = game.project_for_tv(&state);
    assert_eq!(tv.effective_starting_hand_size, 8);
    assert_eq!(tv.draw_penalty_count, 2);

    // Explicit starting_hand_size overrides the 2p default of 8.
    let custom = NopeRules {
        starting_hand_size: 5,
        ..NopeRules::default()
    };
    let state_custom = game.new_match(&p2, &custom.to_map(), 101).unwrap();
    assert_eq!(state_custom.hands[0].len(), 5);

    // 2p double draw pulls 2 cards on miss.
    let mut st = state;
    st.discard = vec![NopeCard::single(NopeColor::Red, 3)];
    st.hands[0] = vec![NopeCard::single(NopeColor::Blue, 1)];
    st.deck = vec![
        NopeCard::single(NopeColor::Yellow, 1),
        NopeCard::single(NopeColor::Green, 1),
    ];
    game.apply_action(&mut st, &p2[0].id, NopeAction::DrawCard)
        .unwrap();
    assert_eq!(st.hands[0].len(), 3);

    // 2p double draw with only 1 card left draws that 1 card without panicking.
    st.active_player_idx = 1;
    st.drew_this_turn = false;
    st.hands[1] = vec![NopeCard::single(NopeColor::Blue, 1)];
    st.discard = vec![NopeCard::single(NopeColor::Red, 3)];
    st.deck = vec![NopeCard::single(NopeColor::Yellow, 2)];
    game.apply_action(&mut st, &p2[1].id, NopeAction::DrawCard)
        .unwrap();
    assert_eq!(st.hands[1].len(), 2);

    // 3p deals 6 cards and draws 1 on miss (even once only 2 active players remain).
    let p3 = make_players(3);
    let mut st3 = game
        .new_match(&p3, &NopeRules::default().to_map(), 101)
        .unwrap();
    assert_eq!(st3.hands[0].len(), 6);
    st3.eliminated[2] = true;
    st3.discard = vec![NopeCard::single(NopeColor::Red, 3)];
    st3.hands[0] = vec![NopeCard::single(NopeColor::Blue, 1)];
    st3.deck = vec![
        NopeCard::single(NopeColor::Yellow, 1),
        NopeCard::single(NopeColor::Green, 1),
    ];
    game.apply_action(&mut st3, &p3[0].id, NopeAction::DrawCard)
        .unwrap();
    assert_eq!(st3.hands[0].len(), 2);
}

#[test]
fn elimination_last_player_standing_and_multi_round_match() {
    let game = NopeGame;
    let players = make_players(3);
    let mut state = game
        .new_match(&players, &preset_rules("best-of-3"), 202)
        .unwrap();

    // Round 1: eliminate p0, then p1 -> p2 wins round 1.
    state.discard = vec![NopeCard::single(NopeColor::Red, 1)];
    state.hands[0] = vec![NopeCard::single(NopeColor::Red, 1)];
    state.hands[1] = vec![NopeCard::single(NopeColor::Red, 1)];
    state.hands[2] = vec![
        NopeCard::single(NopeColor::Blue, 1),
        NopeCard::single(NopeColor::Blue, 2),
    ];

    let events = game
        .apply_action(
            &mut state,
            &players[0].id,
            NopeAction::PlaySet {
                card_indices: vec![0],
            },
        )
        .unwrap();
    assert!(events.iter().any(|e| e.sfx == SfxCue::Bust));
    assert!(state.eliminated[0]);
    assert_eq!(state.phase, NopePhase::Playing);
    assert_eq!(state.active_player_idx, 1);

    let scene = game.project_table_scene(&state);
    assert_eq!(scene.seats[0].status_badge.as_deref(), Some("ELIMINATED"));
    assert_eq!(scene.seats[0].layout, SeatCardLayout::Fan);
    assert!(scene.seats[2].score_label.contains("wins"));

    let events = game
        .apply_action(
            &mut state,
            &players[1].id,
            NopeAction::PlaySet {
                card_indices: vec![0],
            },
        )
        .unwrap();
    assert!(events.iter().any(|e| e.sfx == SfxCue::RoundEnd));
    assert_eq!(state.phase, NopePhase::RoundEnd);
    assert_eq!(state.round_wins, vec![0, 0, 1]);
    assert!(!game.is_match_over(&state));
    assert!(
        game.apply_action(&mut state, &players[2].id, NopeAction::SayNope)
            .is_err()
    );

    // Start round 2 -> starter rotates to player 1.
    game.start_next_round(&mut state, 203).unwrap();
    assert_eq!(state.phase, NopePhase::Playing);
    assert_eq!(state.round_number, 2);
    assert_eq!(state.start_player_idx, 1);
    assert_eq!(state.active_player_idx, 1);
    assert!(state.eliminated.iter().all(|&e| !e));

    // Give p2 two more round wins to trigger GameOver at 3 wins.
    for round_seed in [204u64, 205u64] {
        state.active_player_idx = 0;
        state.discard = vec![NopeCard::single(NopeColor::Red, 1)];
        state.hands[0] = vec![NopeCard::single(NopeColor::Red, 1)];
        state.hands[1] = vec![NopeCard::single(NopeColor::Red, 1)];
        state.hands[2] = vec![NopeCard::single(NopeColor::Blue, 1)];
        game.apply_action(
            &mut state,
            &players[0].id,
            NopeAction::PlaySet {
                card_indices: vec![0],
            },
        )
        .unwrap();
        let evs = game
            .apply_action(
                &mut state,
                &players[1].id,
                NopeAction::PlaySet {
                    card_indices: vec![0],
                },
            )
            .unwrap();
        if round_seed == 204 {
            assert_eq!(state.phase, NopePhase::RoundEnd);
            game.start_next_round(&mut state, 205).unwrap();
        } else {
            assert!(evs.iter().any(|e| e.sfx == SfxCue::Victory));
            assert_eq!(state.phase, NopePhase::GameOver);
            assert!(game.is_match_over(&state));
            assert_eq!(state.winner_ids, vec![players[2].id.clone()]);
        }
    }

    assert!(game.start_next_round(&mut state, 999).is_err());
}

#[test]
fn nominate_as_last_card_ends_two_player_round_and_advances_in_three_player() {
    let game = NopeGame;

    // 2p: p0 plays Nominate as last card -> eliminated -> p1 wins immediately.
    let p2 = make_players(2);
    let mut s2 = game
        .new_match(&p2, &NopeRules::default().to_map(), 11)
        .unwrap();
    s2.hands[0] = vec![NopeCard::nominate()];
    s2.hands[1] = vec![NopeCard::single(NopeColor::Green, 1)];
    game.apply_action(
        &mut s2,
        &p2[0].id,
        NopeAction::PlayAction {
            card_index: 0,
            nominate_target: Some(p2[1].id.clone()),
            nominate_color: Some(NopeColor::Red),
            nominate_count: Some(3),
        },
    )
    .unwrap();
    assert!(s2.eliminated[0]);
    assert_eq!(s2.phase, NopePhase::GameOver);
    assert_eq!(s2.winner_ids, vec![p2[1].id.clone()]);

    // 3p: p0 plays Nominate targeting p2 as last card -> p0 out, turn jumps to p2.
    let p3 = make_players(3);
    let mut s3 = game
        .new_match(&p3, &NopeRules::default().to_map(), 11)
        .unwrap();
    s3.hands[0] = vec![NopeCard::nominate()];
    s3.hands[1] = vec![NopeCard::single(NopeColor::Yellow, 1)];
    s3.hands[2] = vec![NopeCard::single(NopeColor::Green, 1)];
    game.apply_action(
        &mut s3,
        &p3[0].id,
        NopeAction::PlayAction {
            card_index: 0,
            nominate_target: Some(p3[2].id.clone()),
            nominate_color: Some(NopeColor::Red),
            nominate_count: Some(2),
        },
    )
    .unwrap();
    assert!(s3.eliminated[0]);
    assert_eq!(s3.phase, NopePhase::Playing);
    assert_eq!(s3.active_player_idx, 2);
    assert_eq!(current_requirement(&s3).colors, vec![NopeColor::Red]);
    assert_eq!(current_requirement(&s3).count, 2);
}

#[test]
fn privacy_stripping_table_scene_fan_cap_and_serde_round_trips() {
    let game = NopeGame;
    let players = make_players(3);
    let mut state = game
        .new_match(&players, &NopeRules::default().to_map(), 303)
        .unwrap();

    // Give p1 a distinct card key and p0 12 cards (to verify .min(8) cap on scene fan backs).
    state.discard = vec![NopeCard::dual(NopeColor::Red, NopeColor::Blue, 3)];
    state.hands[0] = (0..12)
        .map(|_| NopeCard::single(NopeColor::Yellow, 1))
        .collect();
    state.hands[1] = vec![NopeCard::invisible(NopeColor::Green)];
    state.hands[2] = vec![NopeCard::single(NopeColor::Blue, 2)];

    let p0_view = game.project_for_player(&state, Some(&players[0].id));
    let p0_json = serde_json::to_string(&p0_view).unwrap();
    assert!(!p0_json.contains("act_invisible_green"));
    assert!(!p0_json.contains("c_blue_2"));
    assert_eq!(p0_view.viewer_hand.len(), 12);
    assert_eq!(p0_view.players[1].hand_count, 1);
    assert_eq!(p0_view.requirement.badge_text, "Play 3 RED or BLUE");

    let spec_view = game.project_for_player(&state, None);
    let spec_json = serde_json::to_string(&spec_view).unwrap();
    assert!(spec_view.viewer_hand.is_empty());
    assert!(!spec_view.can_play_set);
    assert!(!spec_view.can_play_action);
    assert!(!spec_view.must_draw);
    assert!(!spec_view.can_say_nope);
    assert!(!spec_json.contains("act_invisible_green"));
    assert!(!spec_json.contains("c_yellow_1"));

    let tv_view = game.project_for_tv(&state);
    let tv_json = serde_json::to_string(&tv_view).unwrap();
    assert!(!tv_json.contains("act_invisible_green"));
    assert!(!tv_json.contains("c_yellow_1"));

    // Scene caps face-down backs at 8 and uses Fan layout.
    let scene = game.project_table_scene(&state);
    assert_eq!(scene.seats[0].layout, SeatCardLayout::Fan);
    assert_eq!(scene.seats[0].cards.len(), 8);
    assert!(scene.seats[0].cards.iter().all(|c| !c.face_up));
    assert!(scene.banner_text.unwrap().contains("Play 3 RED or BLUE"));
    assert!(scene.center_cards.is_empty());

    // Serde round-trips for actions, views, color, and requirement.
    let roundtrip_pview: NopePlayerView = serde_json::from_str(&p0_json).unwrap();
    assert_eq!(roundtrip_pview, p0_view);
    let roundtrip_tv: NopeTvView = serde_json::from_str(&tv_json).unwrap();
    assert_eq!(roundtrip_tv, tv_view);
    let roundtrip_req: ActiveRequirement =
        serde_json::from_str(&serde_json::to_string(&p0_view.requirement).unwrap()).unwrap();
    assert_eq!(roundtrip_req, p0_view.requirement);

    let actions = vec![
        NopeAction::PlaySet {
            card_indices: vec![2, 0],
        },
        NopeAction::PlayAction {
            card_index: 1,
            nominate_target: Some(players[2].id.clone()),
            nominate_color: Some(NopeColor::Yellow),
            nominate_count: Some(3),
        },
        NopeAction::PlayAction {
            card_index: 0,
            nominate_target: None,
            nominate_color: None,
            nominate_count: None,
        },
        NopeAction::DrawCard,
        NopeAction::SayNope,
    ];
    for act in actions {
        let json = serde_json::to_string(&act).unwrap();
        let back: NopeAction = serde_json::from_str(&json).unwrap();
        assert_eq!(back, act);
    }

    // Minimal PlayAction JSON without optional fields should deserialize via serde(default).
    let minimal: NopeAction =
        serde_json::from_str(r#"{"type":"play_action","card_index":3}"#).unwrap();
    assert_eq!(
        minimal,
        NopeAction::PlayAction {
            card_index: 3,
            nominate_target: None,
            nominate_color: None,
            nominate_count: None,
        }
    );
}

#[test]
fn bot_prefers_dual_over_single_and_uses_action_to_avoid_self_elimination() {
    let game = NopeGame;
    let players = make_players(3);
    let mut state = game
        .new_match(&players, &NopeRules::default().to_map(), 77)
        .unwrap();

    // Hand has both Single(Red,1) and Dual(Red,Green,1); bot must spend Dual first!
    state.discard = vec![NopeCard::single(NopeColor::Red, 1)];
    state.hands[0] = vec![
        NopeCard::single(NopeColor::Red, 1),
        NopeCard::dual(NopeColor::Red, NopeColor::Green, 1),
        NopeCard::single(NopeColor::Blue, 2),
        NopeCard::single(NopeColor::Yellow, 2),
    ];
    let action = game.bot_decide(&mut state, &players[0].id, 1).unwrap();
    assert_eq!(
        action,
        NopeAction::PlaySet {
            card_indices: vec![1]
        }
    );

    // Self-elimination dodge: hand has 2 cards and needs 2 RED, plus Reset? Wait:
    // Use [Single(Red, 1), Invisible(Red)] -> playing set eliminates bot, Invisible keeps 1 card!
    state.discard = vec![NopeCard::single(NopeColor::Red, 2)];
    state.hands[0] = vec![
        NopeCard::single(NopeColor::Red, 1),
        NopeCard::invisible(NopeColor::Red),
    ];
    let action = game.bot_decide(&mut state, &players[0].id, 2).unwrap();
    assert_eq!(
        action,
        NopeAction::PlayAction {
            card_index: 1,
            nominate_target: None,
            nominate_color: None,
            nominate_count: None,
        }
    );
}

#[test]
fn kids_basic_mode_uses_92_cards_with_no_actions() {
    let game = NopeGame;
    let players = make_players(4);
    let state = game
        .new_match(&players, &preset_rules("kids-basic"), 404)
        .unwrap();
    assert_eq!(total_cards(&state), 92);
    assert!(state.deck.iter().all(|c| !c.is_action()));
    assert!(state.discard.iter().all(|c| !c.is_action()));
    assert!(state.hands.iter().flatten().all(|c| !c.is_action()));
}

fn run_bot_game(
    player_count: usize,
    preset_id: &str,
    seed: u64,
) -> (Vec<PlayerId>, u64, u64, u64, u16) {
    let game = NopeGame;
    let players = make_players(player_count);
    let rules = preset_rules(preset_id);
    let expected_cards = if preset_id == "kids-basic" { 92 } else { 104 };
    let mut state = game.new_match(&players, &rules, seed).unwrap();
    assert_eq!(total_cards(&state), expected_cards);

    let mut total_actions = 0u64;
    let mut total_nopes = 0u64;
    let mut total_reshuffles = 0u64;
    let mut last_round_reshuffles = 0u64;
    let mut round_seed = seed;

    while !game.is_match_over(&state) {
        if state.phase == NopePhase::RoundEnd {
            total_reshuffles += state.reshuffle_count.saturating_sub(last_round_reshuffles);
            last_round_reshuffles = 0;
            round_seed = round_seed.wrapping_add(10_000);
            game.start_next_round(&mut state, round_seed).unwrap();
            assert_eq!(total_cards(&state), expected_cards);
            continue;
        }

        let active_id = state.players[state.active_player_idx].id.clone();
        let action_seed = round_seed.wrapping_add(total_actions.wrapping_mul(31));
        let action = game
            .bot_decide(&mut state, &active_id, action_seed)
            .unwrap_or_else(|| {
                panic!(
                    "bot returned None during playing (preset={preset_id}, p={player_count}, seed={seed}, step={total_actions})"
                )
            });

        if matches!(action, NopeAction::SayNope) {
            total_nopes += 1;
        }

        game.apply_action(&mut state, &active_id, action)
            .unwrap_or_else(|err| {
                panic!(
                    "bot produced illegal move: {err} (preset={preset_id}, p={player_count}, seed={seed}, step={total_actions})"
                )
            });

        assert_eq!(total_cards(&state), expected_cards);
        total_actions += 1;
        assert!(
            total_actions < 20_000,
            "possible loop/deadlock (preset={preset_id}, p={player_count}, seed={seed})"
        );
        if state.reshuffle_count > last_round_reshuffles {
            total_reshuffles += state.reshuffle_count - last_round_reshuffles;
            last_round_reshuffles = state.reshuffle_count;
        }
    }

    assert!(!state.winner_ids.is_empty());
    (
        state.winner_ids,
        total_actions,
        total_nopes,
        total_reshuffles,
        state.round_number,
    )
}

#[test]
fn fuzz_200_deterministic_bot_games_across_all_player_counts_and_presets() {
    let presets = ["official-nope", "kids-basic", "best-of-3"];
    let mut games_played = 0usize;
    let mut sum_actions = 0u64;
    let mut min_actions = u64::MAX;
    let mut max_actions = 0u64;
    let mut sum_nopes = 0u64;
    let mut sum_reshuffles = 0u64;
    let mut sum_rounds = 0u64;

    for i in 0..200u64 {
        let player_count = 2 + (i as usize % 5); // 2..=6
        let preset_id = presets[(i as usize) % presets.len()];
        let seed = 1000 + i * 17;

        let (winners, actions, nopes, reshuffles, rounds) =
            run_bot_game(player_count, preset_id, seed);
        games_played += 1;
        sum_actions += actions;
        min_actions = min_actions.min(actions);
        max_actions = max_actions.max(actions);
        sum_nopes += nopes;
        sum_reshuffles += reshuffles;
        sum_rounds += u64::from(rounds);

        // Verify deterministic replay on every 10th game.
        if i % 10 == 0 {
            let replay = run_bot_game(player_count, preset_id, seed);
            assert_eq!((winners, actions, nopes, reshuffles, rounds), replay);
        }
    }

    assert_eq!(games_played, 200);
    println!(
        "NOPE! fuzz metrics: games={games_played}, rounds_total={sum_rounds}, actions_total={sum_actions}, actions_avg={:.1}, actions_min={min_actions}, actions_max={max_actions}, nopes_total={sum_nopes}, reshuffles_total={sum_reshuffles}",
        sum_actions as f64 / games_played as f64
    );
}
