use game_skyjo::{
    GAME_ID, GRID_COLS, GRID_ROWS, GRID_SIZE, GridSlot, SkyjoAction, SkyjoEndMode, SkyjoGame,
    SkyjoPhase, SkyjoPlayerView, SkyjoRules, SkyjoState, SkyjoTvView, TurnStage,
    build_standard_deck, built_in_presets, card_accent_hex, card_key, rule_schema,
};
use platform_core::{
    AvatarId, GameActionError, GameModule, PlayerId, PlayerInfo, PlayerRole, RuleValue,
    SeatCardLayout, SfxCue, TableSceneSpec, validate_rules_against_schema,
};
use std::collections::{BTreeMap, BTreeSet};

fn make_players(count: usize, is_bot: bool) -> Vec<PlayerInfo> {
    (0..count)
        .map(|i| PlayerInfo {
            id: PlayerId(format!("p{i}")),
            name: format!("Player {i}"),
            avatar: AvatarId((i % 8) as u8),
            avatar_profile: platform_core::PlayerAvatar::default(),
            is_host: i == 0,
            is_bot,
            connected: true,
            role: PlayerRole::Player,
        })
        .collect()
}

fn default_rules() -> BTreeMap<String, RuleValue> {
    SkyjoRules::default().to_map()
}

fn filled_grid(values: [i8; GRID_SIZE], face_up: bool) -> Vec<GridSlot> {
    values
        .into_iter()
        .map(|v| {
            if face_up {
                GridSlot::FaceUp(v)
            } else {
                GridSlot::Hidden(v)
            }
        })
        .collect()
}

fn complete_initial_reveals(game: &SkyjoGame, state: &mut SkyjoState, slots: &[(usize, usize)]) {
    let ids: Vec<PlayerId> = state.players.iter().map(|p| p.id.clone()).collect();
    for (p_id, &(s1, s2)) in ids.iter().zip(slots.iter()) {
        game.apply_action(state, p_id, SkyjoAction::RevealInitial { slot_index: s1 })
            .expect("first reveal should succeed");
        game.apply_action(state, p_id, SkyjoAction::RevealInitial { slot_index: s2 })
            .expect("second reveal should succeed");
    }
}

#[test]
fn deck_exact_distribution_and_card_keys() {
    let deck = build_standard_deck();
    assert_eq!(deck.len(), 150);

    let mut counts: BTreeMap<i8, usize> = BTreeMap::new();
    for card in deck {
        *counts.entry(card).or_default() += 1;
    }

    assert_eq!(counts.get(&-2), Some(&5));
    assert_eq!(counts.get(&-1), Some(&10));
    assert_eq!(counts.get(&0), Some(&15));
    for v in 1..=12i8 {
        assert_eq!(counts.get(&v), Some(&10), "expected 10 copies of {v}");
    }
    assert_eq!(counts.len(), 15);

    let game = SkyjoGame;
    let desc = game.descriptor();
    assert_eq!(desc.id, GAME_ID);
    assert_eq!(desc.min_players, 2);
    assert_eq!(desc.max_players, 8);
    assert_eq!(desc.card_keys.len(), 16);

    let unique_keys: BTreeSet<&str> = desc.card_keys.iter().map(|k| k.key.as_str()).collect();
    assert_eq!(unique_keys.len(), 16);
    assert!(unique_keys.contains("back"));
    assert!(unique_keys.contains("skyjo_neg2"));
    assert!(unique_keys.contains("skyjo_neg1"));
    for v in 0..=12i8 {
        let expected = format!("skyjo_{v}");
        assert!(unique_keys.contains(expected.as_str()));
        assert_eq!(card_key(v), expected);
    }

    assert!(
        game.new_match(&make_players(1, false), &default_rules(), 1)
            .is_err()
    );
    assert!(
        game.new_match(&make_players(9, false), &default_rules(), 1)
            .is_err()
    );
    for n in 2..=8 {
        let state = game
            .new_match(&make_players(n, false), &default_rules(), n as u64)
            .expect("valid player count");
        assert_eq!(state.deck.len(), 150 - n * GRID_SIZE);
        assert!(state.discard.is_empty());
    }
}

#[test]
fn rules_schema_and_presets_validate() {
    let schema = rule_schema();
    let presets = built_in_presets();
    assert_eq!(presets.len(), 4);

    let ids: BTreeSet<&str> = presets.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        BTreeSet::from([
            "official-skyjo",
            "quick-skyjo",
            "three-round-skyjo",
            "no-doubles",
        ])
    );

    let game = SkyjoGame;
    for preset in &presets {
        assert_eq!(preset.game_id, GAME_ID);
        assert!(preset.built_in);
        validate_rules_against_schema(&schema, &preset.values).expect("preset valid");
        game.validate_rules(&preset.values)
            .expect("engine validates preset");
    }

    let target_field = schema.iter().find(|f| f.key == "target_score").unwrap();
    assert_eq!(
        target_field.visible_when.as_ref().unwrap().equals,
        RuleValue::Enum("score_limit".into())
    );
    let rounds_field = schema.iter().find(|f| f.key == "fixed_rounds").unwrap();
    assert_eq!(
        rounds_field.visible_when.as_ref().unwrap().equals,
        RuleValue::Enum("fixed_rounds".into())
    );

    // Out-of-bounds and step-misaligned checks
    let mut bad = default_rules();
    bad.insert("target_score".into(), RuleValue::Int(105));
    assert!(game.validate_rules(&bad).is_err());

    bad.insert("target_score".into(), RuleValue::Int(30));
    assert!(game.validate_rules(&bad).is_err());

    bad.insert("target_score".into(), RuleValue::Int(100));
    bad.insert("fixed_rounds".into(), RuleValue::Int(13));
    assert!(game.validate_rules(&bad).is_err());
}

#[test]
fn initial_reveal_highest_sum_starts_and_tie_breaks_to_lowest_seat() {
    let game = SkyjoGame;
    let players = make_players(3, false);
    let mut state = game.new_match(&players, &default_rules(), 42).unwrap();

    // p0 sum = 3, p1 sum = 15 (highest!), p2 sum = 15 (tie with p1 -> p1 wins lowest seat!)
    state.grids[0] = filled_grid([1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], false);
    state.grids[1] = filled_grid([7, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], false);
    state.grids[2] = filled_grid([5, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], false);

    // Reject non-initial action during InitialReveal
    assert!(matches!(
        game.apply_action(&mut state, &players[0].id, SkyjoAction::DrawDeck),
        Err(GameActionError::InvalidPhase(_))
    ));

    // Simultaneous reveal: p2 flips first, then p0, then p1
    game.apply_action(
        &mut state,
        &players[2].id,
        SkyjoAction::RevealInitial { slot_index: 0 },
    )
    .unwrap();
    // Reject revealing same slot twice
    assert!(matches!(
        game.apply_action(
            &mut state,
            &players[2].id,
            SkyjoAction::RevealInitial { slot_index: 0 }
        ),
        Err(GameActionError::InvalidTarget(_))
    ));
    game.apply_action(
        &mut state,
        &players[2].id,
        SkyjoAction::RevealInitial { slot_index: 1 },
    )
    .unwrap();
    // Reject 3rd initial reveal
    assert!(matches!(
        game.apply_action(
            &mut state,
            &players[2].id,
            SkyjoAction::RevealInitial { slot_index: 2 }
        ),
        Err(GameActionError::RuleViolation(_))
    ));

    assert_eq!(state.phase, SkyjoPhase::InitialReveal);
    assert!(state.discard.is_empty());

    game.apply_action(
        &mut state,
        &players[0].id,
        SkyjoAction::RevealInitial { slot_index: 0 },
    )
    .unwrap();
    game.apply_action(
        &mut state,
        &players[0].id,
        SkyjoAction::RevealInitial { slot_index: 1 },
    )
    .unwrap();
    game.apply_action(
        &mut state,
        &players[1].id,
        SkyjoAction::RevealInitial { slot_index: 0 },
    )
    .unwrap();
    let events = game
        .apply_action(
            &mut state,
            &players[1].id,
            SkyjoAction::RevealInitial { slot_index: 1 },
        )
        .unwrap();

    assert_eq!(state.phase, SkyjoPhase::Playing);
    assert_eq!(state.active_player_idx, 1);
    assert_eq!(state.discard.len(), 1);
    assert_eq!(state.deck.len(), 150 - 3 * GRID_SIZE - 1);
    assert!(events.iter().any(|e| e.sfx == SfxCue::CardDeal));

    // Also test negative initial sums: p0 = -4, p1 = -1 (p1 should start)
    let mut neg_state = game
        .new_match(&make_players(2, false), &default_rules(), 99)
        .unwrap();
    neg_state.grids[0] = filled_grid([-2, -2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], false);
    neg_state.grids[1] = filled_grid([-1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], false);
    complete_initial_reveals(&game, &mut neg_state, &[(0, 1), (0, 1)]);
    assert_eq!(neg_state.active_player_idx, 1);
}

#[test]
fn turn_stages_and_action_validation() {
    let game = SkyjoGame;
    let players = make_players(2, false);
    let mut state = game.new_match(&players, &default_rules(), 7).unwrap();
    state.grids[0] = filled_grid([9, 9, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11], false);
    state.grids[1] = filled_grid([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12], false);
    complete_initial_reveals(&game, &mut state, &[(0, 1), (0, 1)]);
    assert_eq!(state.active_player_idx, 0);

    // Wrong player cannot act
    assert!(matches!(
        game.apply_action(&mut state, &players[1].id, SkyjoAction::DrawDeck),
        Err(GameActionError::NotYourTurn)
    ));

    // TakeDiscard forces SwapGrid (rejects DiscardAndFlip)
    state.discard.push(0);
    game.apply_action(&mut state, &players[0].id, SkyjoAction::TakeDiscard)
        .unwrap();
    assert_eq!(state.turn_stage, TurnStage::PlaceDiscardCard);
    assert!(matches!(
        game.apply_action(
            &mut state,
            &players[0].id,
            SkyjoAction::DiscardAndFlip { slot_index: 2 }
        ),
        Err(GameActionError::InvalidPhase(_))
    ));
    game.apply_action(
        &mut state,
        &players[0].id,
        SkyjoAction::SwapGrid { slot_index: 0 },
    )
    .unwrap();
    assert_eq!(state.grids[0][0], GridSlot::FaceUp(0));
    assert_eq!(state.discard.last(), Some(&9));
    assert_eq!(state.active_player_idx, 1);

    // DrawDeck allows DiscardAndFlip only on Hidden slots
    game.apply_action(&mut state, &players[1].id, SkyjoAction::DrawDeck)
        .unwrap();
    assert_eq!(state.turn_stage, TurnStage::DecideDrawnCard);
    assert!(matches!(
        game.apply_action(
            &mut state,
            &players[1].id,
            SkyjoAction::DiscardAndFlip { slot_index: 0 }
        ),
        Err(GameActionError::InvalidTarget(_))
    ));
    game.apply_action(
        &mut state,
        &players[1].id,
        SkyjoAction::DiscardAndFlip { slot_index: 2 },
    )
    .unwrap();
    assert_eq!(state.grids[1][2], GridSlot::FaceUp(3));
    assert_eq!(state.active_player_idx, 0);
}

#[test]
fn column_clear_on_swap_flip_and_last_move_edge_case() {
    let game = SkyjoGame;
    let players = make_players(2, false);
    let mut state = game.new_match(&players, &default_rules(), 11).unwrap();
    state.phase = SkyjoPhase::Playing;
    state.active_player_idx = 0;
    state.turn_stage = TurnStage::ChooseAction;
    state.discard = vec![7];

    // Column 0 has two face-up 7s and one hidden slot (index 8) holding 7;
    // all other slots are face-up so clearing col 0 is the LAST move for p0!
    state.grids[0] = vec![
        GridSlot::FaceUp(7),
        GridSlot::FaceUp(2),
        GridSlot::FaceUp(3),
        GridSlot::FaceUp(4),
        GridSlot::FaceUp(7),
        GridSlot::FaceUp(1),
        GridSlot::FaceUp(0),
        GridSlot::FaceUp(5),
        GridSlot::Hidden(7),
        GridSlot::FaceUp(6),
        GridSlot::FaceUp(8),
        GridSlot::FaceUp(9),
    ];
    // Give p1 a column that becomes matching ONLY when revealed at round end!
    state.grids[1] = vec![
        GridSlot::FaceUp(10),
        GridSlot::FaceUp(1),
        GridSlot::FaceUp(2),
        GridSlot::FaceUp(3),
        GridSlot::FaceUp(10),
        GridSlot::FaceUp(4),
        GridSlot::FaceUp(5),
        GridSlot::FaceUp(6),
        GridSlot::Hidden(10),
        GridSlot::FaceUp(1),
        GridSlot::FaceUp(2),
        GridSlot::FaceUp(3),
    ];

    state.deck.push(12);
    game.apply_action(&mut state, &players[0].id, SkyjoAction::DrawDeck)
        .unwrap();
    let events = game
        .apply_action(
            &mut state,
            &players[0].id,
            SkyjoAction::DiscardAndFlip { slot_index: 8 },
        )
        .unwrap();

    // Column 0 cleared AND p0 became opener with 1 final turn left!
    assert_eq!(state.grids[0][0], GridSlot::Cleared);
    assert_eq!(state.grids[0][4], GridSlot::Cleared);
    assert_eq!(state.grids[0][8], GridSlot::Cleared);
    assert_eq!(state.columns_cleared_this_round[0], 1);
    assert_eq!(state.opener_idx, Some(0));
    assert_eq!(state.final_turns_left, 1);
    assert_eq!(state.discard.len(), 5); // initial 7 + discarded 12 + three cleared 7s
    assert_eq!(state.discard.last(), Some(&7));
    assert!(events.iter().any(|e| e.sfx == SfxCue::ColumnClear));

    // Cannot swap into a cleared slot
    state.deck.push(1);
    game.apply_action(&mut state, &players[1].id, SkyjoAction::DrawDeck)
        .unwrap();
    // p1 swaps a non-col-0 face-up slot (leaving slot 8 hidden)
    let end_events = game
        .apply_action(
            &mut state,
            &players[1].id,
            SkyjoAction::SwapGrid { slot_index: 1 },
        )
        .unwrap();

    assert_eq!(state.phase, SkyjoPhase::RoundEnd);
    assert!(end_events.iter().any(|e| e.sfx == SfxCue::ColumnClear));
    // p1's hidden 10 was revealed at round end and cleared column 0!
    assert_eq!(state.grids[1][0], GridSlot::Cleared);
    assert_eq!(state.grids[1][4], GridSlot::Cleared);
    assert_eq!(state.grids[1][8], GridSlot::Cleared);
    assert_eq!(state.columns_cleared_this_round[1], 1);

    // Check TableSceneSpec keeps 12 grid slots aligned with "cleared" placeholder
    let scene = game.project_table_scene(&state);
    assert_eq!(
        scene.seats[0].layout,
        SeatCardLayout::Grid { cols: 4, rows: 3 }
    );
    assert_eq!(scene.seats[0].cards.len(), 12);
    assert_eq!(scene.seats[0].cards[0].card_key, "cleared");
    assert_eq!(scene.seats[0].cards[4].card_key, "cleared");
    assert_eq!(scene.seats[0].cards[8].card_key, "cleared");
    assert_eq!(scene.seats[0].cards[1].accent_hex, card_accent_hex(2));
    assert_eq!(scene.seats[0].cards[6].accent_hex, card_accent_hex(0));
    assert_eq!(scene.seats[0].cards[11].accent_hex, card_accent_hex(9));

    // Verify swapping into a cleared slot is rejected when playing
    let mut cleared_state = game.new_match(&players, &default_rules(), 5).unwrap();
    cleared_state.phase = SkyjoPhase::Playing;
    cleared_state.active_player_idx = 0;
    cleared_state.turn_stage = TurnStage::PlaceDiscardCard;
    cleared_state.drawn_card = Some(1);
    cleared_state.drawn_from_discard = true;
    cleared_state.grids[0][0] = GridSlot::Cleared;
    assert!(matches!(
        game.apply_action(
            &mut cleared_state,
            &players[0].id,
            SkyjoAction::SwapGrid { slot_index: 0 }
        ),
        Err(GameActionError::InvalidTarget(_))
    ));
}

#[test]
fn column_clear_disabled_keeps_matching_columns() {
    let game = SkyjoGame;
    let players = make_players(2, false);
    let mut rules = default_rules();
    rules.insert("column_clear_enabled".into(), RuleValue::Bool(false));

    let mut state = game.new_match(&players, &rules, 3).unwrap();
    state.phase = SkyjoPhase::Playing;
    state.active_player_idx = 0;
    state.turn_stage = TurnStage::ChooseAction;
    state.discard = vec![5];
    state.grids[0] = filled_grid([5, 1, 2, 3, 5, 4, 6, 7, 10, 8, 9, 11], true);
    state.grids[0][8] = GridSlot::Hidden(10);

    game.apply_action(&mut state, &players[0].id, SkyjoAction::TakeDiscard)
        .unwrap();
    let events = game
        .apply_action(
            &mut state,
            &players[0].id,
            SkyjoAction::SwapGrid { slot_index: 8 },
        )
        .unwrap();

    assert!(events.iter().all(|e| e.sfx != SfxCue::ColumnClear));
    assert_eq!(state.grids[0][0], GridSlot::FaceUp(5));
    assert_eq!(state.grids[0][4], GridSlot::FaceUp(5));
    assert_eq!(state.grids[0][8], GridSlot::FaceUp(5));
}

#[test]
fn final_turns_every_other_player_gets_exactly_one_turn() {
    let game = SkyjoGame;
    let players = make_players(3, false);
    let mut state = game.new_match(&players, &default_rules(), 21).unwrap();
    state.phase = SkyjoPhase::Playing;
    state.active_player_idx = 1;
    state.turn_stage = TurnStage::ChooseAction;
    state.discard = vec![2];
    state.deck = vec![3, 4, 5, 6];

    // p1 only has slot 0 hidden
    state.grids[1] = filled_grid([0; 12], true);
    state.grids[1][0] = GridSlot::Hidden(1);
    state.grids[0] = filled_grid([5; 12], false);
    state.grids[2] = filled_grid([5; 12], false);

    // p1 finishes grid
    game.apply_action(&mut state, &players[1].id, SkyjoAction::DrawDeck)
        .unwrap();
    game.apply_action(
        &mut state,
        &players[1].id,
        SkyjoAction::DiscardAndFlip { slot_index: 0 },
    )
    .unwrap();
    assert_eq!(state.opener_idx, Some(1));
    assert_eq!(state.final_turns_left, 2);
    assert_eq!(state.active_player_idx, 2);

    // p2's final turn
    game.apply_action(&mut state, &players[2].id, SkyjoAction::DrawDeck)
        .unwrap();
    game.apply_action(
        &mut state,
        &players[2].id,
        SkyjoAction::DiscardAndFlip { slot_index: 0 },
    )
    .unwrap();
    assert_eq!(state.phase, SkyjoPhase::Playing);
    assert_eq!(state.final_turns_left, 1);
    assert_eq!(state.active_player_idx, 0);

    // p0's final turn ends the round immediately
    game.apply_action(&mut state, &players[0].id, SkyjoAction::DrawDeck)
        .unwrap();
    game.apply_action(
        &mut state,
        &players[0].id,
        SkyjoAction::DiscardAndFlip { slot_index: 0 },
    )
    .unwrap();
    assert_eq!(state.phase, SkyjoPhase::RoundEnd);
    assert!(state.last_round_summary.is_some());
}

#[test]
fn double_opener_penalty_cases() {
    let run_case = |opener_vals: [i8; 12], other_vals: [i8; 12], double_enabled: bool| {
        let game = SkyjoGame;
        let players = make_players(2, false);
        let mut rules = default_rules();
        rules.insert(
            "double_opener_penalty".into(),
            RuleValue::Bool(double_enabled),
        );
        rules.insert("column_clear_enabled".into(), RuleValue::Bool(false));

        let mut state = game.new_match(&players, &rules, 13).unwrap();
        state.phase = SkyjoPhase::Playing;
        state.active_player_idx = 0;
        state.turn_stage = TurnStage::ChooseAction;
        state.discard = vec![0];
        state.deck = vec![0, 0];
        state.grids[0] = filled_grid(opener_vals, true);
        state.grids[0][0] = GridSlot::Hidden(opener_vals[0]);
        state.grids[1] = filled_grid(other_vals, false);

        // p0 flips last hidden slot to trigger opener
        game.apply_action(&mut state, &players[0].id, SkyjoAction::DrawDeck)
            .unwrap();
        game.apply_action(
            &mut state,
            &players[0].id,
            SkyjoAction::DiscardAndFlip { slot_index: 0 },
        )
        .unwrap();
        // p1 takes final turn without changing value (discard deck card & flip slot 0)
        game.apply_action(&mut state, &players[1].id, SkyjoAction::DrawDeck)
            .unwrap();
        game.apply_action(
            &mut state,
            &players[1].id,
            SkyjoAction::DiscardAndFlip { slot_index: 0 },
        )
        .unwrap();

        let summary = state.last_round_summary.unwrap();
        (
            summary.opener_doubled,
            summary.player_results[0].raw_sum,
            summary.player_results[0].round_delta,
        )
    };

    let ones = |n: i8| [n, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

    // Strictly lowest positive -> NOT doubled
    assert_eq!(run_case(ones(4), ones(5), true), (false, 4, 4));
    // Tied lowest positive -> DOUBLED!
    assert_eq!(run_case(ones(4), ones(4), true), (true, 4, 8));
    // Strictly higher positive -> DOUBLED!
    assert_eq!(run_case(ones(10), ones(6), true), (true, 10, 20));
    // Zero tied or higher -> NOT doubled!
    assert_eq!(run_case(ones(0), ones(0), true), (false, 0, 0));
    assert_eq!(run_case(ones(0), ones(-2), true), (false, 0, 0));
    // Negative tied or higher -> NOT doubled!
    assert_eq!(run_case(ones(-1), ones(-2), true), (false, -1, -1));
    assert_eq!(run_case(ones(-2), ones(-2), true), (false, -2, -2));
    // Disabled rule -> NOT doubled even when higher positive
    assert_eq!(run_case(ones(10), ones(6), false), (false, 10, 10));
}

#[test]
fn reshuffle_discard_preserving_top_card() {
    let game = SkyjoGame;
    let players = make_players(2, false);
    let mut state = game.new_match(&players, &default_rules(), 55).unwrap();
    state.phase = SkyjoPhase::Playing;
    state.active_player_idx = 0;
    state.turn_stage = TurnStage::ChooseAction;
    state.deck.clear();
    state.discard = vec![1, 2, 3, 4, 9];

    let events = game
        .apply_action(&mut state, &players[0].id, SkyjoAction::DrawDeck)
        .unwrap();

    assert!(events.iter().any(|e| e.sfx == SfxCue::CardDeal));
    assert_eq!(state.discard, vec![9]);
    assert_eq!(state.deck.len(), 3); // 4 reshuffled minus 1 drawn
    let mut remaining = state.deck.clone();
    remaining.push(state.drawn_card.unwrap());
    remaining.sort_unstable();
    assert_eq!(remaining, vec![1, 2, 3, 4]);
    assert_eq!(state.reshuffle_count, 1);
}

#[test]
fn end_conditions_score_limit_exact_hit_fixed_rounds_and_negative_scores() {
    let game = SkyjoGame;
    let players = make_players(2, false);
    let mut rules = default_rules();
    rules.insert("target_score".into(), RuleValue::Int(40));
    rules.insert("column_clear_enabled".into(), RuleValue::Bool(false));

    let mut state = game.new_match(&players, &rules, 8).unwrap();
    state.total_scores = vec![35, -10];
    state.phase = SkyjoPhase::Playing;
    state.active_player_idx = 0;
    state.turn_stage = TurnStage::ChooseAction;
    state.deck = vec![0, 0];
    state.discard = vec![0];
    state.grids[0] = filled_grid([5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], true);
    state.grids[0][0] = GridSlot::Hidden(5);
    state.grids[1] = filled_grid([-2, -2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], false);

    // p0 lands at 35 + 10 (doubled because -4 < 5!) = 45 >= 40 -> GameOver!
    // Also check exact == 40 triggers GameOver by testing double_opener_penalty = false:
    let mut exact_rules = rules.clone();
    exact_rules.insert("double_opener_penalty".into(), RuleValue::Bool(false));
    let mut exact_state = game.new_match(&players, &exact_rules, 8).unwrap();
    exact_state.total_scores = vec![35, -10];
    exact_state.phase = SkyjoPhase::Playing;
    exact_state.active_player_idx = 0;
    exact_state.turn_stage = TurnStage::ChooseAction;
    exact_state.deck = vec![0, 0];
    exact_state.discard = vec![0];
    exact_state.grids[0] = filled_grid([5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], true);
    exact_state.grids[0][0] = GridSlot::Hidden(5);
    exact_state.grids[1] = filled_grid([-2, -2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], false);

    for st in [&mut state, &mut exact_state] {
        game.apply_action(st, &players[0].id, SkyjoAction::DrawDeck)
            .unwrap();
        game.apply_action(
            st,
            &players[0].id,
            SkyjoAction::DiscardAndFlip { slot_index: 0 },
        )
        .unwrap();
        game.apply_action(st, &players[1].id, SkyjoAction::DrawDeck)
            .unwrap();
        game.apply_action(
            st,
            &players[1].id,
            SkyjoAction::DiscardAndFlip { slot_index: 0 },
        )
        .unwrap();
        assert_eq!(st.phase, SkyjoPhase::GameOver);
        assert!(game.is_match_over(st));
        assert_eq!(st.total_scores[1], -14);
        assert_eq!(st.winner_ids, vec![players[1].id.clone()]);
    }
    assert_eq!(exact_state.total_scores[0], 40);

    // Fixed rounds mode ends exactly after fixed_rounds
    let mut fixed = default_rules();
    fixed.insert(
        "end_mode".into(),
        RuleValue::Enum(SkyjoEndMode::FixedRounds.as_str().into()),
    );
    fixed.insert("fixed_rounds".into(), RuleValue::Int(2));
    fixed.insert("column_clear_enabled".into(), RuleValue::Bool(false));
    let mut fstate = game.new_match(&players, &fixed, 12).unwrap();
    fstate.phase = SkyjoPhase::Playing;
    fstate.deck = vec![0, 0];
    fstate.discard = vec![0];
    fstate.grids[0] = filled_grid([0; 12], true);
    fstate.grids[0][0] = GridSlot::Hidden(0);
    fstate.grids[1] = filled_grid([0; 12], false);
    game.apply_action(&mut fstate, &players[0].id, SkyjoAction::DrawDeck)
        .unwrap();
    game.apply_action(
        &mut fstate,
        &players[0].id,
        SkyjoAction::DiscardAndFlip { slot_index: 0 },
    )
    .unwrap();
    game.apply_action(&mut fstate, &players[1].id, SkyjoAction::DrawDeck)
        .unwrap();
    game.apply_action(
        &mut fstate,
        &players[1].id,
        SkyjoAction::DiscardAndFlip { slot_index: 0 },
    )
    .unwrap();
    assert_eq!(fstate.phase, SkyjoPhase::RoundEnd);

    game.start_next_round(&mut fstate, 13).unwrap();
    assert_eq!(fstate.round_number, 2);
    assert_eq!(fstate.phase, SkyjoPhase::InitialReveal);
    fstate.phase = SkyjoPhase::Playing;
    fstate.deck = vec![0, 0];
    fstate.discard = vec![0];
    fstate.grids[0] = filled_grid([0; 12], true);
    fstate.grids[0][0] = GridSlot::Hidden(0);
    fstate.grids[1] = filled_grid([0; 12], false);
    game.apply_action(&mut fstate, &players[0].id, SkyjoAction::DrawDeck)
        .unwrap();
    game.apply_action(
        &mut fstate,
        &players[0].id,
        SkyjoAction::DiscardAndFlip { slot_index: 0 },
    )
    .unwrap();
    game.apply_action(&mut fstate, &players[1].id, SkyjoAction::DrawDeck)
        .unwrap();
    game.apply_action(
        &mut fstate,
        &players[1].id,
        SkyjoAction::DiscardAndFlip { slot_index: 0 },
    )
    .unwrap();
    assert_eq!(fstate.phase, SkyjoPhase::GameOver);
    // Tie at 0 -> both share victory
    assert_eq!(fstate.winner_ids.len(), 2);
}

#[test]
fn privacy_stripping_and_serde_round_trips() {
    let game = SkyjoGame;
    let players = make_players(2, false);
    let mut state = game.new_match(&players, &default_rules(), 77).unwrap();
    state.grids[0] = filled_grid([12, 11, -2, 3, 4, 5, 6, 7, 8, 9, 10, 1], false);
    state.grids[1] = filled_grid([0, 2, 4, 6, 8, 10, 12, -1, -2, 1, 3, 5], false);
    state.grids[0][0] = GridSlot::Cleared;
    state.grids[0][4] = GridSlot::Cleared;
    state.grids[0][8] = GridSlot::Cleared;
    state.grids[0][1] = GridSlot::FaceUp(11);
    state.grids[1][0] = GridSlot::FaceUp(0);
    state.initial_revealed_count = vec![2, 2];
    state.phase = SkyjoPhase::Playing;
    state.active_player_idx = 0;
    state.turn_stage = TurnStage::ChooseAction;
    state.discard = vec![9];
    state.deck = vec![7, -2];

    // Active player draws -2 from deck
    game.apply_action(&mut state, &players[0].id, SkyjoAction::DrawDeck)
        .unwrap();

    let p0_view = game.project_for_player(&state, Some(&players[0].id));
    let p1_view = game.project_for_player(&state, Some(&players[1].id));
    let spec_view = game.project_for_player(&state, None);
    let tv_view = game.project_for_tv(&state);
    let scene = game.project_table_scene(&state);

    // Drawn deck card ONLY visible to active player p0
    assert_eq!(p0_view.drawn_card, Some(-2));
    assert_eq!(p1_view.drawn_card, None);
    assert_eq!(spec_view.drawn_card, None);
    assert!(tv_view.active_has_drawn_card);
    assert!(!tv_view.drawn_from_discard);
    assert_eq!(tv_view.drawn_discard_card, None);
    assert_eq!(scene.center_cards.len(), 1);
    assert!(!scene.center_cards[0].face_up);
    assert_eq!(scene.center_cards[0].card_key, "back");

    // Cleared and hidden slots NEVER leak values
    for view_players in [
        &p0_view.players,
        &p1_view.players,
        &spec_view.players,
        &tv_view.players,
    ] {
        assert!(view_players[0].cards[0].cleared);
        assert!(!view_players[0].cards[0].face_up);
        assert_eq!(view_players[0].cards[0].value, None);
        assert_eq!(view_players[0].cards[1].value, Some(11));
        for idx in [2, 3, 5, 6, 7, 9, 10, 11] {
            assert!(!view_players[0].cards[idx].face_up);
            assert!(!view_players[0].cards[idx].cleared);
            assert_eq!(view_players[0].cards[idx].value, None);
        }
        for card in view_players[1].cards.iter().take(12).skip(1) {
            assert_eq!(card.value, None);
        }
    }

    // JSON never contains "deck" field or face-down secret card array
    let tv_json = serde_json::to_string(&tv_view).unwrap();
    assert!(!tv_json.contains("\"deck\":"));
    assert!(!tv_json.contains("\"drawn_card\":"));

    // Serde round-trips
    let actions = [
        SkyjoAction::RevealInitial { slot_index: 3 },
        SkyjoAction::DrawDeck,
        SkyjoAction::TakeDiscard,
        SkyjoAction::SwapGrid { slot_index: 7 },
        SkyjoAction::DiscardAndFlip { slot_index: 11 },
    ];
    for act in actions {
        let json = serde_json::to_string(&act).unwrap();
        let back: SkyjoAction = serde_json::from_str(&json).unwrap();
        assert_eq!(back, act);
    }

    let p0_rt: SkyjoPlayerView =
        serde_json::from_str(&serde_json::to_string(&p0_view).unwrap()).unwrap();
    assert_eq!(p0_rt, p0_view);
    let tv_rt: SkyjoTvView = serde_json::from_str(&tv_json).unwrap();
    assert_eq!(tv_rt, tv_view);
    let scene_rt: TableSceneSpec =
        serde_json::from_str(&serde_json::to_string(&scene).unwrap()).unwrap();
    assert_eq!(scene_rt, scene);

    assert_eq!(GRID_COLS, 4);
    assert_eq!(GRID_ROWS, 3);
    assert_eq!(p0_view.grid_cols, 4);
    assert_eq!(p0_view.grid_rows, 3);
}

#[test]
fn bot_prioritizes_low_discard_column_triple_and_high_replacement() {
    let game = SkyjoGame;
    let players = make_players(2, true);
    let mut state = game.new_match(&players, &default_rules(), 31).unwrap();
    state.phase = SkyjoPhase::Playing;
    state.active_player_idx = 0;
    state.turn_stage = TurnStage::ChooseAction;
    state.grids[0] = filled_grid([11, 2, 3, 4, 11, 5, 6, 7, 1, 8, 9, 10], false);
    state.grids[0][0] = GridSlot::FaceUp(11);
    state.grids[0][4] = GridSlot::FaceUp(11);
    state.discard = vec![11];

    // Takes high discard 11 ONLY because it completes a column clear!
    assert_eq!(
        game.bot_decide(&mut state, &players[0].id, 1),
        Some(SkyjoAction::TakeDiscard)
    );
    state.turn_stage = TurnStage::PlaceDiscardCard;
    state.drawn_card = Some(11);
    state.drawn_from_discard = true;
    assert_eq!(
        game.bot_decide(&mut state, &players[0].id, 2),
        Some(SkyjoAction::SwapGrid { slot_index: 8 })
    );

    // Takes low discard (-1) even without matching column
    state.grids[0] = filled_grid([10, 2, 3, 4, 5, 6, 7, 8, 9, 1, 11, 12], false);
    state.grids[0][0] = GridSlot::FaceUp(10);
    state.turn_stage = TurnStage::ChooseAction;
    state.drawn_card = None;
    state.drawn_from_discard = false;
    state.discard = vec![-1];
    assert_eq!(
        game.bot_decide(&mut state, &players[0].id, 3),
        Some(SkyjoAction::TakeDiscard)
    );

    // Replaces highest face-up card (10) with drawn card (2)
    state.turn_stage = TurnStage::DecideDrawnCard;
    state.drawn_card = Some(2);
    assert_eq!(
        game.bot_decide(&mut state, &players[0].id, 4),
        Some(SkyjoAction::SwapGrid { slot_index: 0 })
    );
}

#[test]
fn deterministic_fuzz_200_games() {
    let game = SkyjoGame;
    let presets = built_in_presets();
    let mut total_rounds = 0usize;
    let mut total_actions = 0usize;
    let mut total_column_clears = 0usize;
    let mut total_doubles = 0usize;
    let mut total_reshuffles = 0usize;
    let mut min_total_score = i32::MAX;
    let mut max_total_score = i32::MIN;
    let mut max_actions_in_round = 0usize;

    let mut spot_check_snapshot = None;

    for game_idx in 0..200usize {
        let player_count = 2 + (game_idx % 7); // 2..=8 players
        let preset = &presets[game_idx % presets.len()];
        let players = make_players(player_count, true);
        let seed = 0x51A0_0000_u64.wrapping_add(game_idx as u64 * 997);

        let mut state = game
            .new_match(&players, &preset.values, seed)
            .expect("new_match should succeed");

        let mut round_actions = 0usize;
        let mut match_guard = 0usize;

        while !game.is_match_over(&state) {
            match_guard += 1;
            assert!(
                match_guard <= 10_000,
                "game {game_idx} ({player_count}p, {}) exceeded action guard",
                preset.id
            );

            match state.phase {
                SkyjoPhase::InitialReveal => {
                    let mut acted = false;
                    for (p_idx, p) in players.iter().enumerate() {
                        if state.initial_revealed_count[p_idx] < 2 {
                            let act = game
                                .bot_decide(&mut state, &p.id, seed ^ (total_actions as u64))
                                .expect("bot must decide during initial reveal");
                            game.apply_action(&mut state, &p.id, act)
                                .expect("bot initial action must be legal");
                            total_actions += 1;
                            round_actions += 1;
                            acted = true;
                        }
                    }
                    assert!(acted, "no bot acted in initial reveal");
                }
                SkyjoPhase::Playing => {
                    let active_id = state.players[state.active_player_idx].id.clone();
                    let act = game
                        .bot_decide(&mut state, &active_id, seed ^ (total_actions as u64 * 31))
                        .expect("active bot must decide");
                    let events = game
                        .apply_action(&mut state, &active_id, act)
                        .expect("bot playing action must be legal");

                    for ev in &events {
                        if ev.sfx == SfxCue::ColumnClear {
                            total_column_clears += 1;
                        }
                        if ev.sfx == SfxCue::CardDeal && ev.summary.contains("reshuffled") {
                            total_reshuffles += 1;
                        }
                    }
                    total_actions += 1;
                    round_actions += 1;
                    assert!(
                        round_actions <= 1500,
                        "game {game_idx} round {} stalled after {round_actions} actions",
                        state.round_number
                    );

                    // Card conservation invariant: 150 cards across deck, discard, non-cleared slots, and drawn_card
                    let grid_cards: usize = state
                        .grids
                        .iter()
                        .map(|g| g.iter().filter(|s| !s.is_cleared()).count())
                        .sum();
                    let held = usize::from(state.drawn_card.is_some());
                    assert_eq!(
                        state.deck.len() + state.discard.len() + grid_cards + held,
                        150,
                        "card conservation violated in game {game_idx}"
                    );

                    // Strict privacy check on TV view every turn
                    let tv = game.project_for_tv(&state);
                    for (p_idx, p_view) in tv.players.iter().enumerate() {
                        assert_eq!(p_view.cards.len(), GRID_SIZE);
                        for (s_idx, slot) in p_view.cards.iter().enumerate() {
                            match state.grids[p_idx][s_idx] {
                                GridSlot::Hidden(_) => {
                                    assert!(!slot.face_up && !slot.cleared && slot.value.is_none());
                                }
                                GridSlot::FaceUp(v) => {
                                    assert!(slot.face_up && !slot.cleared && slot.value == Some(v));
                                }
                                GridSlot::Cleared => {
                                    assert!(!slot.face_up && slot.cleared && slot.value.is_none());
                                }
                            }
                        }
                    }
                }
                SkyjoPhase::RoundEnd => {
                    let summary = state.last_round_summary.as_ref().unwrap();
                    total_rounds += 1;
                    if summary.opener_doubled {
                        total_doubles += 1;
                    }
                    max_actions_in_round = max_actions_in_round.max(round_actions);
                    round_actions = 0;

                    let next_seed = seed.wrapping_add(u64::from(state.round_number) * 101);
                    game.start_next_round(&mut state, next_seed)
                        .expect("start_next_round should succeed");
                }
                SkyjoPhase::GameOver => unreachable!(),
            }
        }

        let summary = state.last_round_summary.as_ref().unwrap();
        total_rounds += 1;
        if summary.opener_doubled {
            total_doubles += 1;
        }
        max_actions_in_round = max_actions_in_round.max(round_actions);
        assert!(!state.winner_ids.is_empty());
        for &score in &state.total_scores {
            min_total_score = min_total_score.min(score);
            max_total_score = max_total_score.max(score);
        }

        // Verify SceneCard layout stays strictly 12 slots on GameOver
        let scene = game.project_table_scene(&state);
        assert!(scene.match_over && scene.show_podium && !scene.can_next_round);
        assert!(scene.seats.iter().all(|s| s.cards.len() == GRID_SIZE));

        if game_idx == 0 {
            spot_check_snapshot = Some((state.total_scores.clone(), state.winner_ids.clone()));
        }
    }

    // Re-run game 0 to confirm bit-for-bit determinism
    let players = make_players(2, true);
    let seed = 0x51A0_0000_u64;
    let mut replay = game.new_match(&players, &presets[0].values, seed).unwrap();
    let mut step = 0usize;
    while !game.is_match_over(&replay) {
        match replay.phase {
            SkyjoPhase::InitialReveal => {
                for (p_idx, p) in players.iter().enumerate() {
                    if replay.initial_revealed_count[p_idx] < 2 {
                        let act = game
                            .bot_decide(&mut replay, &p.id, seed ^ (step as u64))
                            .unwrap();
                        game.apply_action(&mut replay, &p.id, act).unwrap();
                        step += 1;
                    }
                }
            }
            SkyjoPhase::Playing => {
                let id = replay.players[replay.active_player_idx].id.clone();
                let act = game
                    .bot_decide(&mut replay, &id, seed ^ (step as u64 * 31))
                    .unwrap();
                game.apply_action(&mut replay, &id, act).unwrap();
                step += 1;
            }
            SkyjoPhase::RoundEnd => {
                let next_seed = seed.wrapping_add(u64::from(replay.round_number) * 101);
                game.start_next_round(&mut replay, next_seed).unwrap();
            }
            SkyjoPhase::GameOver => unreachable!(),
        }
    }
    assert_eq!(
        Some((replay.total_scores, replay.winner_ids)),
        spot_check_snapshot
    );

    println!(
        "Skyjo fuzz summary: games=200 rounds={total_rounds} actions={total_actions} \
         col_clears={total_column_clears} doubles={total_doubles} reshuffles={total_reshuffles} \
         max_actions_in_round={max_actions_in_round} score_range=[{min_total_score}, {max_total_score}]"
    );
}
