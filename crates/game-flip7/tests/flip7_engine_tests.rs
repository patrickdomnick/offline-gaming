use game_flip7::{
    ActionKind, Flip7Action, Flip7Card, Flip7EndMode, Flip7Game, Flip7Phase, Flip7PlayerView,
    Flip7Rules, Flip7State, Flip7TvView, GAME_ID, ModifierKind, PlayerRoundStatus, QueuedStep,
    build_standard_deck, built_in_presets, calculate_hand_score, rule_schema,
};
use platform_core::{
    AvatarId, GameActionError, GameModule, PlayerId, PlayerInfo, PlayerRole, RuleValue,
    SeatCardLayout, SfxCue,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

fn make_players(count: usize) -> Vec<PlayerInfo> {
    (0..count)
        .map(|i| PlayerInfo {
            id: PlayerId(format!("p{i}")),
            name: format!("Player {i}"),
            avatar: AvatarId::default(),
            avatar_profile: platform_core::PlayerAvatar::default(),
            is_host: i == 0,
            is_bot: i > 0,
            connected: true,
            role: PlayerRole::Player,
        })
        .collect()
}

fn blank_playing_state(player_count: usize, rules: Flip7Rules) -> Flip7State {
    let players = make_players(player_count);
    let mut state = Flip7Game
        .new_match(&players, &rules.to_map(), 42)
        .expect("new_match should succeed");
    state.deck.clear();
    state.discard.clear();
    for hand in &mut state.hands {
        hand.clear();
    }
    state.statuses = vec![PlayerRoundStatus::Active; player_count];
    state.frozen = vec![false; player_count];
    state.total_scores = vec![0; player_count];
    state.last_round_scores = vec![0; player_count];
    state.start_player_idx = 0;
    state.active_player_idx = 0;
    state.pending_action = None;
    state.pending_queue = VecDeque::new();
    state.flip7_player_idx = None;
    state.last_round_summary = None;
    state.winner_ids.clear();
    state.phase = Flip7Phase::Playing;
    state
}

fn count_all_cards(state: &Flip7State) -> usize {
    let in_hands: usize = state.hands.iter().map(Vec::len).sum();
    let in_pending = usize::from(state.pending_action.is_some());
    let in_queue = state
        .pending_queue
        .iter()
        .filter(|step| matches!(step, QueuedStep::ChooseActionTarget { .. }))
        .count();
    state.deck.len() + state.discard.len() + in_hands + in_pending + in_queue
}

#[test]
fn descriptor_has_expected_metadata_card_keys_and_presets() {
    let game = Flip7Game;
    let desc = game.descriptor();
    assert_eq!(desc.id, GAME_ID);
    assert_eq!(desc.id, "flip7");
    assert_eq!(desc.min_players, 2);
    assert_eq!(desc.max_players, 8);

    assert_eq!(desc.card_keys.len(), 23);
    let unique_keys: BTreeSet<&str> = desc.card_keys.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(unique_keys.len(), 23);
    assert!(unique_keys.contains("back"));
    for n in 0..=12 {
        assert!(unique_keys.contains(format!("num_{n}").as_str()));
    }
    for key in [
        "mod_plus2",
        "mod_plus4",
        "mod_plus6",
        "mod_plus8",
        "mod_plus10",
        "mod_x2",
        "act_freeze",
        "act_flip_three",
        "act_second_chance",
    ] {
        assert!(unique_keys.contains(key), "missing key {key}");
    }

    let presets = built_in_presets();
    let preset_ids: Vec<&str> = presets.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        preset_ids,
        vec![
            "official-flip7",
            "quick-flip7",
            "three-round-sprint",
            "mega-bonus",
        ]
    );
    for preset in &presets {
        assert!(
            game.validate_rules(&preset.values).is_ok(),
            "preset {} failed validation",
            preset.id
        );
    }

    let schema = rule_schema();
    assert_eq!(schema.len(), 5);
    assert!(game.validate_rules(&desc.default_rules).is_ok());

    let mut bad = desc.default_rules.clone();
    bad.insert("target_score".into(), RuleValue::Int(210));
    assert!(game.validate_rules(&bad).is_err());

    let mut bad_bonus = desc.default_rules.clone();
    bad_bonus.insert("flip7_bonus".into(), RuleValue::Int(45));
    assert!(game.validate_rules(&bad_bonus).is_err());
}

#[test]
fn official_94_card_deck_composition_is_exact() {
    let deck = build_standard_deck();
    assert_eq!(deck.len(), 94);

    let mut counts: BTreeMap<Flip7Card, usize> = BTreeMap::new();
    for card in deck {
        *counts.entry(card).or_insert(0) += 1;
    }

    assert_eq!(counts.get(&Flip7Card::Number(0)), Some(&1));
    let mut num_total = 1usize;
    for n in 1..=12u8 {
        assert_eq!(
            counts.get(&Flip7Card::Number(n)),
            Some(&(n as usize)),
            "wrong count for number {n}"
        );
        num_total += n as usize;
    }
    assert_eq!(num_total, 79);

    for m in ModifierKind::ALL {
        assert_eq!(counts.get(&Flip7Card::Modifier(m)), Some(&1));
    }
    for a in ActionKind::ALL {
        assert_eq!(counts.get(&Flip7Card::Action(a)), Some(&3));
    }
}

#[test]
fn scoring_applies_x2_before_plus_modifiers_and_flip7_bonus() {
    // Prompt example: 5 + 7 with x2 and +10 == (5+7)*2 + 10 = 34
    let hand = [
        Flip7Card::Number(5),
        Flip7Card::Number(7),
        Flip7Card::Modifier(ModifierKind::Times2),
        Flip7Card::Modifier(ModifierKind::Plus10),
    ];
    let score = calculate_hand_score(&hand, false, 15);
    assert_eq!(score.number_sum, 12);
    assert!(score.has_x2);
    assert_eq!(score.plus_modifier_sum, 10);
    assert_eq!(score.flip7_bonus, 0);
    assert_eq!(score.total, 34);

    // Flip 7 with x2 and +4 and +30 custom bonus: (1+2+3+4+5+6+7)*2 + 4 + 30 = 90
    let flip7_hand = [
        Flip7Card::Number(1),
        Flip7Card::Number(2),
        Flip7Card::Number(3),
        Flip7Card::Number(4),
        Flip7Card::Number(5),
        Flip7Card::Number(6),
        Flip7Card::Number(7),
        Flip7Card::Modifier(ModifierKind::Times2),
        Flip7Card::Modifier(ModifierKind::Plus4),
    ];
    let f7 = calculate_hand_score(&flip7_hand, false, 30);
    assert_eq!(f7.distinct_numbers, 7);
    assert_eq!(f7.flip7_bonus, 30);
    assert_eq!(f7.total, 90);

    // Busted always scores 0 regardless of modifiers or Flip 7 count.
    let busted = calculate_hand_score(&flip7_hand, true, 30);
    assert_eq!(busted.total, 0);
    assert_eq!(busted.flip7_bonus, 0);

    // Modifiers only with zero numbers: 0 * 2 + 2 = 2
    let mods_only = [
        Flip7Card::Modifier(ModifierKind::Times2),
        Flip7Card::Modifier(ModifierKind::Plus2),
    ];
    assert_eq!(calculate_hand_score(&mods_only, false, 15).total, 2);
}

#[test]
fn second_chance_saves_from_duplicate_and_extra_must_be_passed() {
    let mut state = blank_playing_state(3, Flip7Rules::default());
    let p0 = PlayerId::from("p0");
    let p1 = PlayerId::from("p1");
    let p2 = PlayerId::from("p2");

    state.hands[0] = vec![
        Flip7Card::Number(7),
        Flip7Card::Action(ActionKind::SecondChance),
    ];
    state.hands[1] = vec![Flip7Card::Action(ActionKind::SecondChance)];
    state.hands[2] = vec![Flip7Card::Number(3)];
    // Deck pops from the back: first p0 draws duplicate SecondChance, then p0 draws duplicate 7.
    state.deck = vec![
        Flip7Card::Number(7),
        Flip7Card::Action(ActionKind::SecondChance),
    ];

    let events = Flip7Game
        .apply_action(&mut state, &p0, Flip7Action::Hit)
        .expect("hit succeeds");
    assert!(events.iter().any(|e| e.sfx == SfxCue::AbilityTrigger));
    let pending = state
        .pending_action
        .as_ref()
        .expect("must pass extra Second Chance");
    assert_eq!(pending.action, ActionKind::SecondChance);
    // Only p2 is eligible because p1 already holds a Second Chance and cannot pass to self.
    assert_eq!(pending.valid_target_indices, vec![2]);

    // Attempting to assign to p1 or self fails.
    assert!(matches!(
        Flip7Game.apply_action(
            &mut state,
            &p0,
            Flip7Action::AssignActionTarget {
                target_player: p1.clone()
            }
        ),
        Err(GameActionError::InvalidTarget(_))
    ));
    assert!(matches!(
        Flip7Game.apply_action(
            &mut state,
            &p0,
            Flip7Action::AssignActionTarget {
                target_player: p0.clone()
            }
        ),
        Err(GameActionError::InvalidTarget(_))
    ));

    // Assigning to p2 transfers it and advances turn to p1.
    Flip7Game
        .apply_action(
            &mut state,
            &p0,
            Flip7Action::AssignActionTarget {
                target_player: p2.clone(),
            },
        )
        .expect("assign to p2 succeeds");
    assert!(state.hands[2].contains(&Flip7Card::Action(ActionKind::SecondChance)));
    assert_eq!(state.active_player_idx, 1);

    // Move turn back to p0 so p0 hits the duplicate 7 and is saved by Second Chance.
    state.active_player_idx = 0;
    let save_events = Flip7Game
        .apply_action(&mut state, &p0, Flip7Action::Hit)
        .expect("duplicate hit succeeds");
    assert!(save_events.iter().any(|e| e.sfx == SfxCue::AbilityTrigger));
    assert_eq!(state.statuses[0], PlayerRoundStatus::Active);
    assert!(!state.hands[0].contains(&Flip7Card::Action(ActionKind::SecondChance)));
    assert_eq!(state.hands[0], vec![Flip7Card::Number(7)]);
    assert_eq!(state.discard.len(), 2);
}

#[test]
fn freeze_banks_target_row_and_respects_self_target_rule() {
    let rules = Flip7Rules {
        allow_self_target_actions: false,
        ..Flip7Rules::default()
    };
    let mut state = blank_playing_state(2, rules);
    let p0 = PlayerId::from("p0");
    let p1 = PlayerId::from("p1");

    state.hands[0] = vec![Flip7Card::Number(10)];
    state.hands[1] = vec![
        Flip7Card::Number(8),
        Flip7Card::Modifier(ModifierKind::Plus6),
    ];
    state.deck = vec![Flip7Card::Action(ActionKind::Freeze)];

    Flip7Game
        .apply_action(&mut state, &p0, Flip7Action::Hit)
        .expect("hit Freeze");
    let pending = state.pending_action.as_ref().expect("pending Freeze");
    assert_eq!(pending.valid_target_indices, vec![1]);
    assert!(matches!(
        Flip7Game.apply_action(
            &mut state,
            &p0,
            Flip7Action::AssignActionTarget {
                target_player: p0.clone()
            }
        ),
        Err(GameActionError::InvalidTarget(_))
    ));

    // Verify TV table scene exposes the pending Freeze card in center_cards.
    let scene = Flip7Game.project_table_scene(&state);
    assert_eq!(scene.center_cards.len(), 1);
    assert_eq!(scene.center_cards[0].card_key, "act_freeze");

    Flip7Game
        .apply_action(
            &mut state,
            &p0,
            Flip7Action::AssignActionTarget {
                target_player: p1.clone(),
            },
        )
        .expect("freeze p1");
    assert_eq!(state.statuses[1], PlayerRoundStatus::Stayed);
    assert!(state.frozen[1]);
    assert_eq!(state.active_player_idx, 0);

    // Check STAYED badge on seat projection.
    let scene_after = Flip7Game.project_table_scene(&state);
    assert!(scene_after.center_cards.is_empty());
    assert_eq!(scene_after.seats[1].status_badge.as_deref(), Some("STAYED"));
    assert_eq!(scene_after.seats[1].layout, SeatCardLayout::Row);
}

#[test]
fn nested_flip_three_queues_actions_without_losing_cards_and_stops_on_bust() {
    let mut state = blank_playing_state(3, Flip7Rules::default());
    let p0 = PlayerId::from("p0");
    let p1 = PlayerId::from("p1");
    let p2 = PlayerId::from("p2");

    state.hands[0] = vec![Flip7Card::Number(2)];
    state.hands[1] = vec![Flip7Card::Number(4)];
    state.hands[2] = vec![Flip7Card::Number(6)];

    // Deck top-to-bottom (popped from end):
    // 1. p0 hits FlipThree
    // 2. p1 flip 1: Freeze (deferred)
    // 3. p1 flip 2: FlipThree (deferred)
    // 4. p1 flip 3: Number(9)
    // 5. p2 flip 1: Number(11)
    // 6. p2 flip 2: Number(11) (BUST! stops before flip 3)
    // 7. unused card: Number(12)
    state.deck = vec![
        Flip7Card::Number(12),
        Flip7Card::Number(11),
        Flip7Card::Number(11),
        Flip7Card::Number(9),
        Flip7Card::Action(ActionKind::FlipThree),
        Flip7Card::Action(ActionKind::Freeze),
        Flip7Card::Action(ActionKind::FlipThree),
    ];
    let starting_cards = count_all_cards(&state);

    Flip7Game
        .apply_action(&mut state, &p0, Flip7Action::Hit)
        .expect("p0 draws FlipThree");
    assert_eq!(count_all_cards(&state), starting_cards);

    Flip7Game
        .apply_action(
            &mut state,
            &p0,
            Flip7Action::AssignActionTarget {
                target_player: p1.clone(),
            },
        )
        .expect("assign FlipThree to p1");
    assert_eq!(count_all_cards(&state), starting_cards);

    // Deferred actions resolve FIFO: p1 first assigns Freeze, then assigns nested FlipThree.
    let pending_freeze = state.pending_action.as_ref().expect("queued Freeze");
    assert_eq!(pending_freeze.source_idx, 1);
    assert_eq!(pending_freeze.action, ActionKind::Freeze);
    assert_eq!(state.active_player_idx, 1);

    Flip7Game
        .apply_action(
            &mut state,
            &p1,
            Flip7Action::AssignActionTarget {
                target_player: p0.clone(),
            },
        )
        .expect("p1 freezes p0");
    assert_eq!(state.statuses[0], PlayerRoundStatus::Stayed);
    assert_eq!(count_all_cards(&state), starting_cards);

    let pending_nested = state.pending_action.as_ref().expect("queued FlipThree");
    assert_eq!(pending_nested.source_idx, 1);
    assert_eq!(pending_nested.action, ActionKind::FlipThree);

    let events = Flip7Game
        .apply_action(
            &mut state,
            &p1,
            Flip7Action::AssignActionTarget {
                target_player: p2.clone(),
            },
        )
        .expect("p1 sends nested FlipThree to p2");
    assert!(events.iter().any(|e| e.sfx == SfxCue::Bust));
    assert_eq!(state.statuses[2], PlayerRoundStatus::Busted);
    // Bust stopped flip 3 before drawing Number(12).
    assert_eq!(state.deck, vec![Flip7Card::Number(12)]);
    assert_eq!(count_all_cards(&state), starting_cards);
    // Turn advances past frozen p0 to remaining active p1.
    assert_eq!(state.active_player_idx, 1);
}

#[test]
fn flip_three_bust_discards_deferred_actions() {
    let mut state = blank_playing_state(2, Flip7Rules::default());
    let p0 = PlayerId::from("p0");
    let p1 = PlayerId::from("p1");

    state.hands[1] = vec![Flip7Card::Number(8)];
    // Top-to-bottom: FlipThree for p0, then for p1: Freeze (deferred), duplicate 8 (BUST!).
    state.deck = vec![
        Flip7Card::Number(3),
        Flip7Card::Number(8),
        Flip7Card::Action(ActionKind::Freeze),
        Flip7Card::Action(ActionKind::FlipThree),
    ];
    let starting_cards = count_all_cards(&state);

    Flip7Game
        .apply_action(&mut state, &p0, Flip7Action::Hit)
        .expect("draw FlipThree");
    Flip7Game
        .apply_action(
            &mut state,
            &p0,
            Flip7Action::AssignActionTarget { target_player: p1 },
        )
        .expect("assign FlipThree");

    assert_eq!(state.statuses[1], PlayerRoundStatus::Busted);
    assert!(state.pending_action.is_none());
    assert!(
        state
            .discard
            .contains(&Flip7Card::Action(ActionKind::Freeze))
    );
    assert_eq!(state.deck, vec![Flip7Card::Number(3)]);
    assert_eq!(count_all_cards(&state), starting_cards);
}

#[test]
fn flip_seven_immediately_ends_round_and_grants_bonus() {
    let rules = Flip7Rules {
        flip7_bonus: 20,
        ..Flip7Rules::default()
    };
    let mut state = blank_playing_state(2, rules);
    let p0 = PlayerId::from("p0");

    state.hands[0] = vec![
        Flip7Card::Number(1),
        Flip7Card::Number(2),
        Flip7Card::Number(3),
        Flip7Card::Number(4),
        Flip7Card::Number(5),
        Flip7Card::Number(6),
    ];
    state.hands[1] = vec![
        Flip7Card::Number(12),
        Flip7Card::Modifier(ModifierKind::Plus4),
    ];
    state.deck = vec![Flip7Card::Number(7)];

    let events = Flip7Game
        .apply_action(&mut state, &p0, Flip7Action::Hit)
        .expect("hit 7th number");
    assert!(events.iter().any(|e| e.sfx == SfxCue::FlipSeven));
    assert!(events.iter().any(|e| e.sfx == SfxCue::RoundEnd));
    assert_eq!(state.phase, Flip7Phase::RoundEnd);
    assert_eq!(state.statuses[0], PlayerRoundStatus::FlipSeven);
    assert_eq!(state.statuses[1], PlayerRoundStatus::Stayed);
    // p0: (1+2+3+4+5+6+7) + 20 = 48; p1: 12 + 4 = 16
    assert_eq!(state.total_scores[0], 48);
    assert_eq!(state.total_scores[1], 16);

    let scene = Flip7Game.project_table_scene(&state);
    assert!(scene.show_podium);
    assert!(scene.can_next_round);
    assert_eq!(scene.seats[0].status_badge.as_deref(), Some("FLIP 7!"));
    assert_eq!(scene.seats[1].status_badge.as_deref(), Some("STAYED"));
    // Standings sorted descending by score.
    assert_eq!(scene.standings[0].score, 48);
    assert_eq!(scene.standings[1].score, 16);
}

#[test]
fn deck_reshuffles_discard_across_rounds_and_conserves_94_cards() {
    let rules = Flip7Rules {
        end_mode: Flip7EndMode::FixedRounds,
        fixed_rounds: 3,
        ..Flip7Rules::default()
    };
    let players = make_players(2);
    let mut state = Flip7Game
        .new_match(&players, &rules.to_map(), 1001)
        .expect("new_match");
    assert_eq!(count_all_cards(&state), 94);

    // Move almost all deck cards to discard so a Hit triggers reshuffle.
    while !state.deck.is_empty() {
        if let Some(c) = state.deck.pop() {
            state.discard.push(c);
        }
    }
    state.pending_action = None;
    state.pending_queue.clear();
    state.statuses = vec![PlayerRoundStatus::Active; 2];
    state.hands[0] = vec![Flip7Card::Number(0)];
    state.hands[1] = vec![Flip7Card::Number(1)];
    state.active_player_idx = 0;

    let p0 = players[0].id.clone();
    let events = Flip7Game
        .apply_action(&mut state, &p0, Flip7Action::Hit)
        .expect("hit triggers reshuffle");
    assert!(events.iter().any(|e| e.summary.contains("Reshuffled")));
    assert!(!state.deck.is_empty());
    assert_eq!(count_all_cards(&state), 94);
}

#[test]
fn projections_never_leak_draw_deck_order_and_roundtrip_serde() {
    let players = make_players(4);
    let rules = Flip7Rules::default().to_map();
    let state_a = Flip7Game
        .new_match(&players, &rules, 77)
        .expect("new_match");
    let mut state_b = state_a.clone();
    state_b.deck.reverse();

    let viewer = Some(&players[0].id);
    let pv_a = Flip7Game.project_for_player(&state_a, viewer);
    let pv_b = Flip7Game.project_for_player(&state_b, viewer);
    assert_eq!(
        serde_json::to_value(&pv_a).unwrap(),
        serde_json::to_value(&pv_b).unwrap()
    );

    let tv_a = Flip7Game.project_for_tv(&state_a);
    let tv_b = Flip7Game.project_for_tv(&state_b);
    assert_eq!(
        serde_json::to_value(&tv_a).unwrap(),
        serde_json::to_value(&tv_b).unwrap()
    );

    let scene_a = Flip7Game.project_table_scene(&state_a);
    let scene_b = Flip7Game.project_table_scene(&state_b);
    assert_eq!(
        serde_json::to_value(&scene_a).unwrap(),
        serde_json::to_value(&scene_b).unwrap()
    );

    // Serde round-trip for actions and views.
    for action in [
        Flip7Action::Hit,
        Flip7Action::Stay,
        Flip7Action::AssignActionTarget {
            target_player: PlayerId::from("p2"),
        },
    ] {
        let json = serde_json::to_string(&action).unwrap();
        let back: Flip7Action = serde_json::from_str(&json).unwrap();
        assert_eq!(back, action);
    }

    let pv_json = serde_json::to_string(&pv_a).unwrap();
    let pv_back: Flip7PlayerView = serde_json::from_str(&pv_json).unwrap();
    assert_eq!(pv_back, pv_a);

    let tv_json = serde_json::to_string(&tv_a).unwrap();
    let tv_back: Flip7TvView = serde_json::from_str(&tv_json).unwrap();
    assert_eq!(tv_back, tv_a);
}

#[test]
fn deterministic_200_game_bot_fuzz_across_2_to_8_players_and_presets() {
    let game = Flip7Game;
    let presets = built_in_presets();
    let mut total_rounds = 0usize;
    let mut total_actions = 0usize;
    let mut flip7_wins = 0usize;
    let mut busts = 0usize;
    let mut max_rounds_in_game = 0usize;

    for game_idx in 0..200u64 {
        let player_count = 2 + (game_idx as usize % 7); // 2..=8 players
        let preset = &presets[game_idx as usize % presets.len()];
        let mut rules = preset.values.clone();
        // Also exercise allow_self_target_actions = false on half of the games.
        if game_idx % 2 == 1 {
            rules.insert("allow_self_target_actions".into(), RuleValue::Bool(false));
        }
        let players = make_players(player_count);
        let match_seed = 0xF117_0000_0000_0000 ^ (game_idx.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut state = game
            .new_match(&players, &rules, match_seed)
            .expect("new_match in fuzz");
        assert_eq!(count_all_cards(&state), 94);

        let mut steps_in_game = 0usize;
        let mut rounds_in_game = 1usize;

        while !game.is_match_over(&state) {
            assert!(
                steps_in_game < 15_000,
                "game {game_idx} ({player_count}p, {}) exceeded step cap",
                preset.id
            );

            match state.phase {
                Flip7Phase::Playing => {
                    let active_id = state.players[state.active_player_idx].id.clone();
                    let action_seed =
                        match_seed ^ (steps_in_game as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                    let action = game
                        .bot_decide(&mut state, &active_id, action_seed)
                        .expect("active bot must produce an action");
                    let events = game
                        .apply_action(&mut state, &active_id, action)
                        .expect("bot action must always be legal");
                    for ev in &events {
                        if ev.sfx == SfxCue::Bust {
                            busts += 1;
                        }
                        if ev.sfx == SfxCue::FlipSeven {
                            flip7_wins += 1;
                        }
                    }
                    assert_eq!(
                        count_all_cards(&state),
                        94,
                        "card conservation violated in game {game_idx}"
                    );
                    total_actions += 1;
                }
                Flip7Phase::RoundEnd => {
                    let round_seed =
                        match_seed ^ (rounds_in_game as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
                    game.start_next_round(&mut state, round_seed)
                        .expect("start_next_round succeeds");
                    assert_eq!(count_all_cards(&state), 94);
                    rounds_in_game += 1;
                }
                Flip7Phase::GameOver => break,
            }
            steps_in_game += 1;
        }

        assert_eq!(count_all_cards(&state), 94);
        assert!(!state.winner_ids.is_empty());
        let scene = game.project_table_scene(&state);
        assert!(scene.match_over);
        assert!(!scene.can_next_round);
        assert!(scene.standings.windows(2).all(|w| w[0].score >= w[1].score));

        total_rounds += rounds_in_game;
        max_rounds_in_game = max_rounds_in_game.max(rounds_in_game);
    }

    assert!(total_rounds >= 200);
    assert!(total_actions > 2000);
    assert!(busts > 0);
    eprintln!(
        "FUZZ SUMMARY: games=200 total_rounds={total_rounds} max_rounds={max_rounds_in_game} total_actions={total_actions} busts={busts} flip7_events={flip7_wins}"
    );
}
