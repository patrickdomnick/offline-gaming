use game_uno::{
    GAME_ID, MAX_PLAYERS, MIN_PLAYERS, STARTING_HAND_SIZE, UnoAction, UnoCard, UnoCardKind,
    UnoColor, UnoDirection, UnoGame, UnoPhase, UnoPlayerView, UnoRules, UnoScoringMode, UnoState,
    UnoTvView, build_standard_deck, built_in_presets, rule_schema,
};
use platform_core::{
    AvatarId, GameActionError, GameModule, PlayerId, PlayerInfo, PlayerRole, RuleValue,
    SeatCardLayout, SfxCue, validate_rules_against_schema,
};
use std::collections::{BTreeMap, BTreeSet};

fn make_players(count: usize) -> Vec<PlayerInfo> {
    (0..count)
        .map(|i| PlayerInfo {
            id: PlayerId(format!("p{i}")),
            name: format!("Player {i}"),
            avatar: AvatarId((i % 8) as u8),
            avatar_profile: platform_core::PlayerAvatar::default(),
            is_host: i == 0,
            is_bot: true,
            connected: true,
            role: PlayerRole::Player,
        })
        .collect()
}

fn default_rules_map() -> BTreeMap<String, RuleValue> {
    UnoRules::default().to_map()
}

fn preset_map(id: &str) -> BTreeMap<String, RuleValue> {
    built_in_presets()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap_or_else(|| panic!("missing preset '{id}'"))
        .values
}

fn assert_card_conservation(state: &UnoState) {
    let total: usize =
        state.deck.len() + state.discard.len() + state.hands.iter().map(Vec::len).sum::<usize>();
    assert_eq!(
        total,
        108,
        "card conservation violated: deck={} discard={} hands={:?}",
        state.deck.len(),
        state.discard.len(),
        state.hands.iter().map(Vec::len).collect::<Vec<_>>()
    );
}

#[test]
fn deck_has_108_official_cards_and_55_unique_card_keys() {
    let deck = build_standard_deck();
    assert_eq!(deck.len(), 108);

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for card in &deck {
        *counts.entry(card.card_key()).or_default() += 1;
    }

    for color in UnoColor::ALL {
        let c = color.as_str();
        assert_eq!(counts.get(&format!("{c}_0")), Some(&1));
        for n in 1..=9u8 {
            assert_eq!(counts.get(&format!("{c}_{n}")), Some(&2));
        }
        assert_eq!(counts.get(&format!("{c}_skip")), Some(&2));
        assert_eq!(counts.get(&format!("{c}_reverse")), Some(&2));
        assert_eq!(counts.get(&format!("{c}_draw2")), Some(&2));
    }
    assert_eq!(counts.get("wild"), Some(&4));
    assert_eq!(counts.get("wild_draw4"), Some(&4));
    assert_eq!(counts.len(), 54); // 54 playable card keys + "back" = 55 total

    let desc = UnoGame.descriptor();
    assert_eq!(desc.id, GAME_ID);
    assert_eq!(desc.min_players, MIN_PLAYERS);
    assert_eq!(desc.max_players, MAX_PLAYERS);
    assert_eq!(desc.card_keys.len(), 55);

    let unique_keys: BTreeSet<&str> = desc.card_keys.iter().map(|k| k.key.as_str()).collect();
    assert_eq!(unique_keys.len(), 55);
    assert!(unique_keys.contains("back"));
    assert!(unique_keys.contains("wild"));
    assert!(unique_keys.contains("wild_draw4"));
    for card_key in counts.keys() {
        assert!(
            unique_keys.contains(card_key.as_str()),
            "missing card_key '{card_key}'"
        );
    }
}

#[test]
fn descriptor_rules_and_presets_validate() {
    let desc = UnoGame.descriptor();
    let schema = rule_schema();
    assert_eq!(desc.rule_schema, schema);
    assert!(validate_rules_against_schema(&schema, &desc.default_rules).is_ok());
    assert!(UnoGame.validate_rules(&desc.default_rules).is_ok());

    let target_field = schema.iter().find(|f| f.key == "target_score").unwrap();
    let vis = target_field.visible_when.as_ref().unwrap();
    assert_eq!(vis.key, "scoring_mode");
    assert_eq!(vis.equals, RuleValue::Enum("target_score".into()));

    let presets = built_in_presets();
    let preset_ids: Vec<&str> = presets.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        preset_ids,
        vec!["official-uno", "chaos-house-rules", "tournament-500"]
    );
    for preset in &presets {
        assert_eq!(preset.game_id, GAME_ID);
        assert!(preset.built_in);
        assert!(UnoGame.validate_rules(&preset.values).is_ok());
    }

    // Invalid player counts rejected.
    assert!(
        UnoGame
            .new_match(&make_players(1), &default_rules_map(), 1)
            .is_err()
    );
    assert!(
        UnoGame
            .new_match(&make_players(9), &default_rules_map(), 1)
            .is_err()
    );

    // Invalid step alignment on target_score rejected.
    let mut bad = default_rules_map();
    bad.insert("target_score".into(), RuleValue::Int(525));
    assert!(UnoGame.validate_rules(&bad).is_err());
}

#[test]
fn initial_flip_card_never_wild_draw_four_and_handles_all_specials() {
    let players = make_players(4);
    let mut saw_skip = false;
    let mut saw_reverse = false;
    let mut saw_draw2 = false;
    let mut saw_wild = false;

    for seed in 0..200u64 {
        let state = UnoGame
            .new_match(&players, &default_rules_map(), seed)
            .unwrap();
        assert_card_conservation(&state);
        let top = *state.discard.last().unwrap();
        assert_ne!(
            top.kind,
            UnoCardKind::WildDrawFour,
            "opening flip card must never be Wild Draw Four (seed {seed})"
        );
        match top.kind {
            UnoCardKind::Skip => {
                saw_skip = true;
                // Dealer=0, left_of_dealer=1 skipped -> player 2 starts.
                assert_eq!(state.active_player_idx, 2);
                assert_eq!(state.hands[1].len(), STARTING_HAND_SIZE);
            }
            UnoCardKind::Reverse => {
                saw_reverse = true;
                assert_eq!(state.direction, UnoDirection::CounterClockwise);
                assert_eq!(state.active_player_idx, 0);
            }
            UnoCardKind::DrawTwo => {
                saw_draw2 = true;
                // Official non-stacking: left_of_dealer draws 2 and is skipped.
                assert_eq!(state.hands[1].len(), STARTING_HAND_SIZE + 2);
                assert_eq!(state.active_player_idx, 2);
                assert_eq!(state.pending_draw, 0);
            }
            UnoCardKind::Wild => {
                saw_wild = true;
                assert_eq!(state.active_color, None);
                assert_eq!(state.active_player_idx, 1);
                // Any card in player 1's hand should be playable on opening Wild.
                let view = UnoGame.project_for_player(&state, Some(&PlayerId("p1".into())));
                assert_eq!(view.playable_indices.len(), view.viewer_hand.len());
            }
            UnoCardKind::Number(_) => {
                assert_eq!(state.active_player_idx, 1);
                assert_eq!(state.active_color, top.color);
            }
            UnoCardKind::WildDrawFour => unreachable!(),
        }
    }
    assert!(saw_skip && saw_reverse && saw_draw2 && saw_wild);

    // Verify opening DrawTwo with stacking enabled leaves pending_draw = 2 on left_of_dealer.
    let stack_rules = UnoRules {
        stack_draw_two: true,
        ..UnoRules::default()
    }
    .to_map();
    let mut saw_stacked_open = false;
    for seed in 0..200u64 {
        let state = UnoGame.new_match(&players, &stack_rules, seed).unwrap();
        if state.discard.last().unwrap().kind == UnoCardKind::DrawTwo {
            assert_eq!(state.pending_draw, 2);
            assert_eq!(state.pending_draw_kind, Some(UnoCardKind::DrawTwo));
            assert_eq!(state.active_player_idx, 1);
            assert_eq!(state.hands[1].len(), STARTING_HAND_SIZE);
            saw_stacked_open = true;
            break;
        }
    }
    assert!(saw_stacked_open);
}

#[test]
fn skip_reverse_and_two_player_reverse_acts_as_skip() {
    // 2-player Reverse acts like Skip.
    let mut state = UnoGame
        .new_match(&make_players(2), &default_rules_map(), 7)
        .unwrap();
    state.active_player_idx = 0;
    state.direction = UnoDirection::Clockwise;
    state.discard = vec![UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(3))];
    state.active_color = Some(UnoColor::Red);
    state.hands[0] = vec![
        UnoCard::new_colored(UnoColor::Red, UnoCardKind::Reverse),
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(4)),
    ];
    state.hands[1] = vec![
        UnoCard::new_colored(UnoColor::Green, UnoCardKind::Number(1)),
        UnoCard::new_colored(UnoColor::Green, UnoCardKind::Number(2)),
    ];

    let events = UnoGame
        .apply_action(
            &mut state,
            &PlayerId("p0".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: true,
            },
        )
        .unwrap();
    assert_eq!(state.direction, UnoDirection::CounterClockwise);
    assert_eq!(state.active_player_idx, 0, "2-player reverse keeps turn");
    assert!(events.iter().any(|e| e.sfx == SfxCue::SkipReverse));

    // 4-player Skip and Reverse.
    let mut s4 = UnoGame
        .new_match(&make_players(4), &default_rules_map(), 8)
        .unwrap();
    s4.active_player_idx = 0;
    s4.direction = UnoDirection::Clockwise;
    s4.discard = vec![UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(5))];
    s4.active_color = Some(UnoColor::Blue);
    s4.hands[0] = vec![
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Skip),
        UnoCard::new_colored(UnoColor::Yellow, UnoCardKind::Number(1)),
    ];
    s4.hands[2] = vec![
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Reverse),
        UnoCard::new_colored(UnoColor::Yellow, UnoCardKind::Number(2)),
    ];

    UnoGame
        .apply_action(
            &mut s4,
            &PlayerId("p0".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: true,
            },
        )
        .unwrap();
    assert_eq!(s4.active_player_idx, 2, "p1 should be skipped");

    UnoGame
        .apply_action(
            &mut s4,
            &PlayerId("p2".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: true,
            },
        )
        .unwrap();
    assert_eq!(s4.direction, UnoDirection::CounterClockwise);
    assert_eq!(s4.active_player_idx, 1, "direction flipped to CCW: 2 -> 1");
}

#[test]
fn draw_two_and_wild_draw_four_standard_and_stacking() {
    // Non-stacking standard +2 and WD4 (also verifying WD4 requires chosen_color).
    let mut std_state = UnoGame
        .new_match(&make_players(3), &default_rules_map(), 1)
        .unwrap();
    std_state.active_player_idx = 0;
    std_state.direction = UnoDirection::Clockwise;
    std_state.discard = vec![UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(1))];
    std_state.active_color = Some(UnoColor::Red);
    std_state.hands[0] = vec![
        UnoCard::new_colored(UnoColor::Red, UnoCardKind::DrawTwo),
        UnoCard::wild_draw_four(),
        UnoCard::new_colored(UnoColor::Green, UnoCardKind::Number(9)),
    ];
    std_state.hands[1] = vec![UnoCard::new_colored(UnoColor::Red, UnoCardKind::DrawTwo); 2];
    let p1_before = std_state.hands[1].len();

    UnoGame
        .apply_action(
            &mut std_state,
            &PlayerId("p0".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: false,
            },
        )
        .unwrap();
    assert_eq!(std_state.hands[1].len(), p1_before + 2);
    assert_eq!(std_state.active_player_idx, 2);

    // WD4 requires chosen_color.
    std_state.active_player_idx = 0;
    let err = UnoGame
        .apply_action(
            &mut std_state,
            &PlayerId("p0".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: false,
            },
        )
        .unwrap_err();
    assert!(matches!(err, GameActionError::InvalidPayload(_)));

    let p1_before_wd4 = std_state.hands[1].len();
    UnoGame
        .apply_action(
            &mut std_state,
            &PlayerId("p0".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: Some(UnoColor::Green),
                swap_target: None,
                call_uno: false,
            },
        )
        .unwrap();
    assert_eq!(std_state.active_color, Some(UnoColor::Green));
    assert_eq!(std_state.hands[1].len(), p1_before_wd4 + 4);
    assert_eq!(std_state.active_player_idx, 2);

    // Stacking +2 -> +2 -> +4 -> draw 8.
    let stack_rules = UnoRules {
        stack_draw_two: true,
        stack_draw_four: true,
        ..UnoRules::default()
    }
    .to_map();
    let mut s = UnoGame
        .new_match(&make_players(4), &stack_rules, 2)
        .unwrap();
    s.active_player_idx = 0;
    s.direction = UnoDirection::Clockwise;
    s.discard = vec![UnoCard::new_colored(
        UnoColor::Yellow,
        UnoCardKind::Number(2),
    )];
    s.active_color = Some(UnoColor::Yellow);
    s.hands[0] = vec![
        UnoCard::new_colored(UnoColor::Yellow, UnoCardKind::DrawTwo),
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(8)),
    ];
    s.hands[1] = vec![
        UnoCard::new_colored(UnoColor::Red, UnoCardKind::DrawTwo),
        UnoCard::new_colored(UnoColor::Green, UnoCardKind::Number(4)),
    ];
    s.hands[2] = vec![
        UnoCard::wild_draw_four(),
        UnoCard::new_colored(UnoColor::Green, UnoCardKind::Number(5)),
    ];
    s.hands[3] = vec![
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::DrawTwo), // cannot stack +2 on +4
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(6)),
    ];

    // p0 plays +2 -> pending 2.
    UnoGame
        .apply_action(
            &mut s,
            &PlayerId("p0".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: true,
            },
        )
        .unwrap();
    assert_eq!(s.pending_draw, 2);
    assert_eq!(s.active_player_idx, 1);

    // p1 cannot play non-stack card.
    assert!(
        UnoGame
            .apply_action(
                &mut s,
                &PlayerId("p1".into()),
                UnoAction::PlayCard {
                    card_index: 1,
                    chosen_color: None,
                    swap_target: None,
                    call_uno: false,
                },
            )
            .is_err()
    );

    // p1 stacks +2 -> pending 4.
    UnoGame
        .apply_action(
            &mut s,
            &PlayerId("p1".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: true,
            },
        )
        .unwrap();
    assert_eq!(s.pending_draw, 4);
    assert_eq!(s.active_player_idx, 2);

    // p2 stacks +4 on +2 -> pending 8.
    UnoGame
        .apply_action(
            &mut s,
            &PlayerId("p2".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: Some(UnoColor::Blue),
                swap_target: None,
                call_uno: true,
            },
        )
        .unwrap();
    assert_eq!(s.pending_draw, 8);
    assert_eq!(s.pending_draw_kind, Some(UnoCardKind::WildDrawFour));
    assert_eq!(s.active_player_idx, 3);

    // p3 cannot stack +2 on +4.
    let view_p3 = UnoGame.project_for_player(&s, Some(&PlayerId("p3".into())));
    assert!(view_p3.playable_indices.is_empty());
    assert!(
        UnoGame
            .apply_action(
                &mut s,
                &PlayerId("p3".into()),
                UnoAction::PlayCard {
                    card_index: 0,
                    chosen_color: None,
                    swap_target: None,
                    call_uno: false,
                },
            )
            .is_err()
    );

    // p3 accepts draw 8 penalty and loses turn.
    UnoGame
        .apply_action(&mut s, &PlayerId("p3".into()), UnoAction::DrawCard)
        .unwrap();
    assert_eq!(s.hands[3].len(), 10);
    assert_eq!(s.pending_draw, 0);
    assert_eq!(s.pending_draw_kind, None);
    assert_eq!(s.active_player_idx, 0);
}

#[test]
fn seven_zero_swap_and_rotation_and_final_card_win() {
    let rules = UnoRules {
        seven_zero_swap: true,
        ..UnoRules::default()
    }
    .to_map();
    let mut state = UnoGame.new_match(&make_players(3), &rules, 11).unwrap();
    state.active_player_idx = 0;
    state.direction = UnoDirection::Clockwise;
    state.discard = vec![UnoCard::new_colored(
        UnoColor::Green,
        UnoCardKind::Number(3),
    )];
    state.active_color = Some(UnoColor::Green);
    let h0_rest = UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(9));
    let h1 = vec![
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(1)),
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(2)),
    ];
    let h2 = vec![
        UnoCard::new_colored(UnoColor::Yellow, UnoCardKind::Number(4)),
        UnoCard::new_colored(UnoColor::Green, UnoCardKind::Number(0)),
    ];
    state.hands[0] = vec![
        UnoCard::new_colored(UnoColor::Green, UnoCardKind::Number(7)),
        h0_rest,
    ];
    state.hands[1] = h1.clone();
    state.hands[2] = h2.clone();

    // Missing swap_target rejected.
    assert!(
        UnoGame
            .apply_action(
                &mut state,
                &PlayerId("p0".into()),
                UnoAction::PlayCard {
                    card_index: 0,
                    chosen_color: None,
                    swap_target: None,
                    call_uno: false,
                },
            )
            .is_err()
    );
    // Self swap rejected.
    assert!(
        UnoGame
            .apply_action(
                &mut state,
                &PlayerId("p0".into()),
                UnoAction::PlayCard {
                    card_index: 0,
                    chosen_color: None,
                    swap_target: Some(PlayerId("p0".into())),
                    call_uno: false,
                },
            )
            .is_err()
    );

    // Swap p0 with p2.
    UnoGame
        .apply_action(
            &mut state,
            &PlayerId("p0".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: Some(PlayerId("p2".into())),
                call_uno: false,
            },
        )
        .unwrap();
    assert_eq!(state.hands[0], h2);
    assert_eq!(state.hands[2], vec![h0_rest]);
    assert_eq!(state.active_player_idx, 1);

    // p1 plays a non-7/0, wait: let p1 pass via playing Green 0 (rotates clockwise: 0->1, 1->2, 2->0).
    state.hands[1] = vec![
        UnoCard::new_colored(UnoColor::Green, UnoCardKind::Number(0)),
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(5)),
    ];
    let p0_before = state.hands[0].clone();
    let p2_before = state.hands[2].clone();
    let p1_after_play = vec![UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(5))];
    UnoGame
        .apply_action(
            &mut state,
            &PlayerId("p1".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: true,
            },
        )
        .unwrap();
    assert_eq!(state.hands[1], p0_before);
    assert_eq!(state.hands[2], p1_after_play);
    assert_eq!(state.hands[0], p2_before);

    // Playing 0 as final card wins immediately (does NOT rotate empty hand!).
    state.active_player_idx = 0;
    state.hands[0] = vec![UnoCard::new_colored(
        UnoColor::Yellow,
        UnoCardKind::Number(0),
    )];
    UnoGame
        .apply_action(
            &mut state,
            &PlayerId("p0".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: false,
            },
        )
        .unwrap();
    assert_eq!(state.phase, UnoPhase::GameOver);
    assert_eq!(state.winner_ids, vec![PlayerId("p0".into())]);
}

#[test]
fn jump_in_out_of_turn_and_action_effects() {
    let rules = UnoRules {
        jump_in: true,
        uno_call_penalty: true,
        ..UnoRules::default()
    }
    .to_map();
    let mut state = UnoGame.new_match(&make_players(4), &rules, 12).unwrap();
    state.active_player_idx = 0;
    state.direction = UnoDirection::Clockwise;
    state.discard = vec![UnoCard::new_colored(UnoColor::Red, UnoCardKind::Skip)];
    state.active_color = Some(UnoColor::Red);
    state.hands[0] = vec![UnoCard::new_colored(UnoColor::Red, UnoCardKind::Skip)]; // same card but it IS p0's turn
    state.hands[2] = vec![
        UnoCard::new_colored(UnoColor::Red, UnoCardKind::Skip),
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(3)),
    ];
    state.hands[3] = vec![UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Skip)]; // wrong color

    // Active player cannot use JumpIn.
    assert!(
        UnoGame
            .apply_action(
                &mut state,
                &PlayerId("p0".into()),
                UnoAction::JumpIn { card_index: 0 },
            )
            .is_err()
    );
    // Wrong color cannot JumpIn.
    assert!(
        UnoGame
            .apply_action(
                &mut state,
                &PlayerId("p3".into()),
                UnoAction::JumpIn { card_index: 0 },
            )
            .is_err()
    );

    let view_p2 = UnoGame.project_for_player(&state, Some(&PlayerId("p2".into())));
    assert_eq!(view_p2.jump_in_indices, vec![0]);

    // p2 jumps in with Red Skip -> p3 skipped -> p0 active! Also p2 now has 1 card and is catchable.
    UnoGame
        .apply_action(
            &mut state,
            &PlayerId("p2".into()),
            UnoAction::JumpIn { card_index: 0 },
        )
        .unwrap();
    assert_eq!(state.active_player_idx, 0);
    assert_eq!(state.hands[2].len(), 1);
    assert!(state.uno_vulnerable[2]);
}

#[test]
fn draw_until_playable_and_pass_after_draw_and_drawn_card_restriction() {
    let rules = UnoRules {
        draw_until_playable: true,
        ..UnoRules::default()
    }
    .to_map();
    let mut state = UnoGame.new_match(&make_players(2), &rules, 3).unwrap();
    state.active_player_idx = 0;
    state.discard = vec![UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(5))];
    state.active_color = Some(UnoColor::Red);
    state.hands[0] = vec![UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(9))];
    // Top of deck is last element (pop order): Green 1, Blue 2, Yellow 5 (playable!).
    state.deck = vec![
        UnoCard::new_colored(UnoColor::Yellow, UnoCardKind::Number(5)),
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(2)),
        UnoCard::new_colored(UnoColor::Green, UnoCardKind::Number(1)),
    ];

    UnoGame
        .apply_action(&mut state, &PlayerId("p0".into()), UnoAction::DrawCard)
        .unwrap();
    assert_eq!(state.hands[0].len(), 4);
    assert_eq!(state.drawn_card_index, Some(3));
    assert_eq!(state.active_player_idx, 0);

    // Cannot play original card #0 after drawing; must play drawn card #3 or pass.
    let view = UnoGame.project_for_player(&state, Some(&PlayerId("p0".into())));
    assert_eq!(view.playable_indices, vec![3]);
    assert!(view.can_pass_after_draw);
    assert!(
        UnoGame
            .apply_action(
                &mut state,
                &PlayerId("p0".into()),
                UnoAction::PlayCard {
                    card_index: 0,
                    chosen_color: None,
                    swap_target: None,
                    call_uno: false,
                },
            )
            .is_err()
    );

    UnoGame
        .apply_action(&mut state, &PlayerId("p0".into()), UnoAction::PassAfterDraw)
        .unwrap();
    assert_eq!(state.drawn_card_index, None);
    assert_eq!(state.active_player_idx, 1);
}

#[test]
fn uno_call_precall_catch_and_disabled_penalty() {
    let mut state = UnoGame
        .new_match(&make_players(3), &default_rules_map(), 5)
        .unwrap();
    state.active_player_idx = 0;
    state.discard = vec![UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(1))];
    state.active_color = Some(UnoColor::Red);
    state.hands[0] = vec![
        UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(2)),
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(9)),
    ];
    state.hands[1] = vec![
        UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(3)),
        UnoCard::new_colored(UnoColor::Green, UnoCardKind::Number(4)),
    ];

    // p0 drops to 1 card without calling UNO -> vulnerable!
    UnoGame
        .apply_action(
            &mut state,
            &PlayerId("p0".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: false,
            },
        )
        .unwrap();
    assert!(state.uno_vulnerable[0]);
    let v_p2 = UnoGame.project_for_player(&state, Some(&PlayerId("p2".into())));
    assert_eq!(v_p2.catchable_player_ids, vec![PlayerId("p0".into())]);

    // p2 catches p0 -> p0 draws 2 penalty cards!
    let events = UnoGame
        .apply_action(
            &mut state,
            &PlayerId("p2".into()),
            UnoAction::CatchUno {
                target_player: PlayerId("p0".into()),
            },
        )
        .unwrap();
    assert_eq!(state.hands[0].len(), 3);
    assert!(!state.uno_vulnerable[0]);
    assert!(events.iter().any(|e| e.sfx == SfxCue::Penalty));

    // p1 pre-calls UNO while holding 2 cards, then plays down to 1 -> NOT vulnerable!
    UnoGame
        .apply_action(&mut state, &PlayerId("p1".into()), UnoAction::CallUno)
        .unwrap();
    UnoGame
        .apply_action(
            &mut state,
            &PlayerId("p1".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: false,
            },
        )
        .unwrap();
    assert_eq!(state.hands[1].len(), 1);
    assert!(!state.uno_vulnerable[1]);
    assert!(state.uno_called_badge[1]);
    assert!(
        UnoGame
            .apply_action(
                &mut state,
                &PlayerId("p2".into()),
                UnoAction::CatchUno {
                    target_player: PlayerId("p1".into()),
                },
            )
            .is_err()
    );

    // When uno_call_penalty is false, dropping to 1 card without calling UNO is not catchable.
    let no_pen = UnoRules {
        uno_call_penalty: false,
        ..UnoRules::default()
    }
    .to_map();
    let mut s2 = UnoGame.new_match(&make_players(2), &no_pen, 6).unwrap();
    s2.active_player_idx = 0;
    s2.discard = vec![UnoCard::new_colored(
        UnoColor::Green,
        UnoCardKind::Number(1),
    )];
    s2.active_color = Some(UnoColor::Green);
    s2.hands[0] = vec![
        UnoCard::new_colored(UnoColor::Green, UnoCardKind::Number(2)),
        UnoCard::new_colored(UnoColor::Yellow, UnoCardKind::Number(9)),
    ];
    UnoGame
        .apply_action(
            &mut s2,
            &PlayerId("p0".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: false,
            },
        )
        .unwrap();
    assert!(!s2.uno_vulnerable[0]);
    assert!(
        UnoGame
            .apply_action(
                &mut s2,
                &PlayerId("p1".into()),
                UnoAction::CatchUno {
                    target_player: PlayerId("p0".into()),
                },
            )
            .is_err()
    );
}

#[test]
fn card_point_values_and_scoring_target_score() {
    let rules = UnoRules {
        scoring_mode: UnoScoringMode::TargetScore,
        target_score: 100,
        ..UnoRules::default()
    }
    .to_map();
    let mut state = UnoGame.new_match(&make_players(2), &rules, 9).unwrap();
    state.active_player_idx = 0;
    state.discard = vec![UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(5))];
    state.active_color = Some(UnoColor::Red);
    state.hands[0] = vec![UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(8))];
    // p1 holds: 0 (0) + 7 (7) + Skip (20) + Reverse (20) + DrawTwo (20) + Wild (50) + WD4 (50) = 167 pts.
    state.hands[1] = vec![
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(0)),
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(7)),
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Skip),
        UnoCard::new_colored(UnoColor::Yellow, UnoCardKind::Reverse),
        UnoCard::new_colored(UnoColor::Green, UnoCardKind::DrawTwo),
        UnoCard::wild(),
        UnoCard::wild_draw_four(),
    ];

    UnoGame
        .apply_action(
            &mut state,
            &PlayerId("p0".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: false,
            },
        )
        .unwrap();
    assert_eq!(state.phase, UnoPhase::GameOver);
    assert_eq!(state.total_scores[0], 167);
    assert_eq!(state.winner_ids, vec![PlayerId("p0".into())]);

    // When below target_score, round ends in RoundEnd and start_next_round advances cleanly.
    let mut multi = UnoGame
        .new_match(&make_players(2), &preset_map("tournament-500"), 10)
        .unwrap();
    multi.active_player_idx = 0;
    multi.discard = vec![UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(5))];
    multi.active_color = Some(UnoColor::Red);
    multi.hands[0] = vec![UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(1))];
    multi.hands[1] = vec![UnoCard::new_colored(UnoColor::Yellow, UnoCardKind::Skip)]; // 20 pts
    UnoGame
        .apply_action(
            &mut multi,
            &PlayerId("p0".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: false,
            },
        )
        .unwrap();
    assert_eq!(multi.phase, UnoPhase::RoundEnd);
    assert_eq!(multi.total_scores[0], 20);
    assert!(!UnoGame.is_match_over(&multi));

    UnoGame.start_next_round(&mut multi, 11).unwrap();
    assert_eq!(multi.phase, UnoPhase::Playing);
    assert_eq!(multi.round_number, 2);
    assert_eq!(multi.total_scores[0], 20);
    assert_card_conservation(&multi);
}

#[test]
fn reshuffle_and_total_deck_exhaustion_graceful_termination() {
    let mut state = UnoGame
        .new_match(&make_players(2), &default_rules_map(), 42)
        .unwrap();
    state.active_player_idx = 0;
    state.hands[0] = vec![UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(1))];
    state.hands[1] = vec![
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(2)),
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(3)),
    ];
    // Put 2 cards in discard (top Red 9 + bottom Green 4) and empty deck -> triggers reshuffle.
    state.deck.clear();
    state.discard = vec![
        UnoCard::new_colored(UnoColor::Green, UnoCardKind::Number(4)),
        UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(9)),
    ];
    state.active_color = Some(UnoColor::Red);

    UnoGame
        .apply_action(&mut state, &PlayerId("p0".into()), UnoAction::DrawCard)
        .unwrap();
    assert_eq!(state.hands[0].len(), 2);
    assert_eq!(
        state.hands[0][1],
        UnoCard::new_colored(UnoColor::Green, UnoCardKind::Number(4))
    );
    assert_eq!(state.discard.len(), 1);
    assert_eq!(state.reshuffle_count, 1);

    // Exhausted deck & single-card discard: repeated passes trigger deadlock cleanly without panic.
    state.deck.clear();
    state.discard = vec![UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(9))];
    state.hands[0] = vec![UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(1))];
    state.hands[1] = vec![
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(2)),
        UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(3)),
    ];
    for _ in 0..4 {
        if UnoGame.is_match_over(&state) {
            break;
        }
        let active_id = state.players[state.active_player_idx].id.clone();
        UnoGame
            .apply_action(&mut state, &active_id, UnoAction::DrawCard)
            .unwrap();
    }
    assert_eq!(state.phase, UnoPhase::GameOver);
    assert!(state.last_round_summary.as_ref().unwrap().deck_deadlock);
    assert_eq!(state.winner_ids, vec![PlayerId("p0".into())]);
}

#[test]
fn privacy_stripping_for_players_spectator_and_tv() {
    let state = UnoGame
        .new_match(&make_players(3), &default_rules_map(), 77)
        .unwrap();
    let p0_view = UnoGame.project_for_player(&state, Some(&PlayerId("p0".into())));
    assert_eq!(p0_view.viewer_hand.len(), state.hands[0].len());
    assert_eq!(p0_view.players.len(), 3);
    assert_eq!(p0_view.players[1].hand_count, state.hands[1].len());

    let p0_json = serde_json::to_value(&p0_view).unwrap();
    for seat in p0_json["players"].as_array().unwrap() {
        assert!(seat.get("cards").is_none());
        assert!(seat.get("hand").is_none());
    }

    // Spectator sees NO hands at all.
    let spec_view = UnoGame.project_for_player(&state, None);
    assert!(spec_view.viewer_hand.is_empty());
    assert!(spec_view.playable_indices.is_empty());
    assert!(spec_view.jump_in_indices.is_empty());
    assert!(!spec_view.can_call_uno);
    assert!(spec_view.catchable_player_ids.is_empty());

    // TV view contains NO hands at all.
    let tv_view = UnoGame.project_for_tv(&state);
    let tv_json = serde_json::to_value(&tv_view).unwrap();
    assert!(tv_json.get("viewer_hand").is_none());
    assert!(tv_json.get("hands").is_none());
    for seat in tv_json["players"].as_array().unwrap() {
        assert!(seat.get("cards").is_none());
        assert!(seat.get("hand").is_none());
        assert!(seat.get("hand_count").is_some());
    }
}

#[test]
fn table_scene_projection_wild_indicator_fan_cap_badges_and_podium() {
    let mut state = UnoGame
        .new_match(&make_players(3), &default_rules_map(), 55)
        .unwrap();
    state.discard = vec![UnoCard::wild()];
    state.active_color = Some(UnoColor::Yellow);
    state.direction = UnoDirection::CounterClockwise;
    state.hands[0] = vec![UnoCard::new_colored(UnoColor::Red, UnoCardKind::Number(1)); 14];
    state.hands[1] = vec![UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(2))];
    state.uno_called_badge[1] = true;
    state.hands[2] = vec![UnoCard::new_colored(
        UnoColor::Green,
        UnoCardKind::Number(3),
    )];
    state.uno_vulnerable[2] = true;

    let scene = UnoGame.project_table_scene(&state);
    assert_eq!(scene.game_id, GAME_ID);
    assert_eq!(scene.discard_top.as_ref().unwrap().card_key, "wild");
    assert_eq!(scene.center_cards.len(), 1);
    assert_eq!(
        scene.center_cards[0].accent_hex,
        UnoColor::Yellow.accent_hex()
    );
    assert!(
        scene
            .banner_text
            .as_deref()
            .unwrap()
            .contains("COUNTER-CLOCKWISE")
    );
    assert_eq!(scene.seats[0].layout, SeatCardLayout::Fan);
    assert_eq!(scene.seats[0].cards.len(), 10, "face-down fan capped at 10");
    assert!(scene.seats[0].cards.iter().all(|c| !c.face_up));
    assert_eq!(scene.seats[1].status_badge.as_deref(), Some("UNO!"));
    assert_eq!(scene.seats[2].status_badge.as_deref(), Some("CATCH UNO!"));
    assert!(!scene.show_podium);

    // Finish round and verify podium state.
    state.active_player_idx = 1;
    state.discard = vec![UnoCard::new_colored(UnoColor::Blue, UnoCardKind::Number(2))];
    state.active_color = Some(UnoColor::Blue);
    UnoGame
        .apply_action(
            &mut state,
            &PlayerId("p1".into()),
            UnoAction::PlayCard {
                card_index: 0,
                chosen_color: None,
                swap_target: None,
                call_uno: false,
            },
        )
        .unwrap();
    let end_scene = UnoGame.project_table_scene(&state);
    assert!(end_scene.show_podium);
    assert!(end_scene.match_over);
    assert!(end_scene.standings[0].is_winner);
    assert_eq!(end_scene.standings[0].player_id, PlayerId("p1".into()));
}

#[test]
fn serde_round_trips_for_actions_views_and_omitted_defaults() {
    let actions = vec![
        UnoAction::CallUno,
        UnoAction::CatchUno {
            target_player: PlayerId("p2".into()),
        },
        UnoAction::PlayCard {
            card_index: 3,
            chosen_color: Some(UnoColor::Green),
            swap_target: Some(PlayerId("p1".into())),
            call_uno: true,
        },
        UnoAction::DrawCard,
        UnoAction::PassAfterDraw,
        UnoAction::JumpIn { card_index: 1 },
    ];
    for action in actions {
        let json = serde_json::to_string(&action).unwrap();
        let parsed: UnoAction = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, action);
    }

    // Minimal play_card JSON with omitted optional fields deserializes cleanly.
    let minimal: UnoAction =
        serde_json::from_str(r#"{"type":"play_card","card_index":0}"#).unwrap();
    assert_eq!(
        minimal,
        UnoAction::PlayCard {
            card_index: 0,
            chosen_color: None,
            swap_target: None,
            call_uno: false,
        }
    );

    let state = UnoGame
        .new_match(&make_players(3), &default_rules_map(), 100)
        .unwrap();
    let pv = UnoGame.project_for_player(&state, Some(&PlayerId("p0".into())));
    let pv_rt: UnoPlayerView = serde_json::from_str(&serde_json::to_string(&pv).unwrap()).unwrap();
    assert_eq!(pv_rt, pv);

    let tv = UnoGame.project_for_tv(&state);
    let tv_rt: UnoTvView = serde_json::from_str(&serde_json::to_string(&tv).unwrap()).unwrap();
    assert_eq!(tv_rt, tv);
}

#[test]
fn fuzz_200_bot_games_across_2_to_8_players_and_all_presets() {
    let preset_ids = ["official-uno", "chaos-house-rules", "tournament-500"];
    let mut total_actions = 0usize;
    let mut total_rounds = 0usize;
    let mut total_reshuffles = 0u64;
    let mut total_jump_ins = 0usize;
    let mut total_swaps = 0usize;
    let mut total_stacks = 0usize;
    let mut total_uno_calls = 0usize;

    for game_idx in 0..200usize {
        let player_count = 2 + (game_idx % 7); // 2..=8 players
        let preset_id = preset_ids[game_idx % preset_ids.len()];
        let players = make_players(player_count);
        let rules = preset_map(preset_id);
        let seed = 10_000 + game_idx as u64;

        let mut state = UnoGame.new_match(&players, &rules, seed).unwrap();
        assert_card_conservation(&state);

        let mut steps = 0usize;
        let max_steps = 8_000usize;
        while !UnoGame.is_match_over(&state) {
            steps += 1;
            assert!(
                steps <= max_steps,
                "game {game_idx} (players={player_count}, preset={preset_id}) exceeded {max_steps} steps"
            );

            if state.phase == UnoPhase::RoundEnd {
                total_reshuffles += state.reshuffle_count;
                total_rounds += 1;
                UnoGame
                    .start_next_round(&mut state, seed.wrapping_add(steps as u64 * 31))
                    .unwrap();
                assert_card_conservation(&state);
                continue;
            }

            // Check privacy & projection invariants on every turn periodically and at start.
            if steps == 1 || steps.is_multiple_of(25) {
                let spec = UnoGame.project_for_player(&state, None);
                assert!(spec.viewer_hand.is_empty());
                assert!(spec.playable_indices.is_empty());
                let tv = UnoGame.project_for_tv(&state);
                assert_eq!(tv.players.len(), player_count);
                let scene = UnoGame.project_table_scene(&state);
                for seat in &scene.seats {
                    assert!(seat.cards.len() <= 10);
                    assert_eq!(seat.layout, SeatCardLayout::Fan);
                }
            }

            // Check if any off-turn bot wants to Jump-In or CatchUno first (deterministic sweep).
            let mut acted = false;
            for offset in 1..player_count {
                let seat_idx = (state.active_player_idx + offset) % player_count;
                let pid = state.players[seat_idx].id.clone();
                let bot_seed = seed
                    .wrapping_mul(17)
                    .wrapping_add(steps as u64 * 97)
                    .wrapping_add(seat_idx as u64);
                if let Some(action) = UnoGame.bot_decide(&mut state, &pid, bot_seed) {
                    if matches!(action, UnoAction::JumpIn { .. }) {
                        total_jump_ins += 1;
                    }
                    let events = UnoGame
                        .apply_action(&mut state, &pid, action)
                        .unwrap_or_else(|e| panic!("off-turn bot failed in game {game_idx}: {e}"));
                    total_actions += 1;
                    for ev in &events {
                        if ev.sfx == SfxCue::UnoCalled {
                            total_uno_calls += 1;
                        } else if ev.sfx == SfxCue::CardSwap {
                            total_swaps += 1;
                        }
                    }
                    assert_card_conservation(&state);
                    acted = true;
                    break;
                }
            }
            if acted {
                continue;
            }

            // Otherwise active seat acts.
            let active_id = state.players[state.active_player_idx].id.clone();
            let bot_seed = seed
                .wrapping_mul(31)
                .wrapping_add(steps as u64 * 131)
                .wrapping_add(state.active_player_idx as u64);
            let action = UnoGame
                .bot_decide(&mut state, &active_id, bot_seed)
                .unwrap_or_else(|| panic!("active bot returned None in game {game_idx}"));
            let had_pending = state.pending_draw > 0;
            let events = UnoGame
                .apply_action(&mut state, &active_id, action.clone())
                .unwrap_or_else(|e| {
                    panic!(
                        "active bot action {action:?} failed in game {game_idx} (preset={preset_id}): {e}"
                    )
                });
            if had_pending && matches!(action, UnoAction::PlayCard { .. }) {
                total_stacks += 1;
            }
            for ev in &events {
                if ev.sfx == SfxCue::UnoCalled {
                    total_uno_calls += 1;
                } else if ev.sfx == SfxCue::CardSwap {
                    total_swaps += 1;
                }
            }
            total_actions += 1;
            assert_card_conservation(&state);
        }

        total_rounds += 1;
        total_reshuffles += state.reshuffle_count;
        assert!(!state.winner_ids.is_empty());
        assert!(state.last_round_summary.is_some());
    }

    assert!(
        total_actions > 5_000,
        "unexpectedly few actions: {total_actions}"
    );
    assert!(total_uno_calls > 100, "expected UNO calls during fuzzing");
    assert!(
        total_jump_ins > 0,
        "expected jump-ins in chaos preset games"
    );
    assert!(total_swaps > 0, "expected 7-0 swaps in chaos preset games");
    assert!(
        total_stacks > 0,
        "expected +2/+4 stacks in chaos preset games"
    );
    eprintln!(
        "UNO fuzz OK: games=200 actions={total_actions} rounds={total_rounds} reshuffles={total_reshuffles} jump_ins={total_jump_ins} swaps={total_swaps} stacks={total_stacks} uno_calls={total_uno_calls}"
    );
}
