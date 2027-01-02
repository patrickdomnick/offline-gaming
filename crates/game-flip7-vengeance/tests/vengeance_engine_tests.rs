use game_flip7_vengeance::{
    Flip7VengeanceGame, GAME_ID, PendingPromptKind, PendingTask, PlayerRoundStatus,
    VengeanceAction, VengeanceCard, VengeancePhase, VengeancePlayerView, VengeanceRules,
    VengeanceState, VengeanceTvView, build_standard_deck, built_in_presets, compute_line_score,
    holds_lucky_13, holds_special_zero, holds_unlucky_7, rule_schema, unique_number_count,
};
use platform_core::{
    AvatarId, GameActionError, GameModule, PlayerId, PlayerInfo, PlayerRole, RuleValue,
    SeatCardLayout, TableSceneSpec,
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

fn pid(i: usize) -> PlayerId {
    PlayerId(format!("p{i}"))
}

fn total_cards_in_game(state: &VengeanceState) -> usize {
    let lines: usize = state.lines.iter().map(Vec::len).sum();
    let pending: usize = state
        .pending_stack
        .iter()
        .filter(|t| {
            matches!(
                t,
                PendingTask::AssignModifier { .. }
                    | PendingTask::AssignActionTarget { .. }
                    | PendingTask::ResolveSwap { .. }
                    | PendingTask::ResolveSteal { .. }
                    | PendingTask::ResolveDiscard { .. }
            )
        })
        .count();
    state.deck.len() + state.discard.len() + lines + pending
}

/// Builds a controlled match state with explicit lines, statuses, and top-of-deck cards
/// (last element in `deck_top_first` reversed becomes next card popped).
fn controlled_state(
    player_count: usize,
    rules: VengeanceRules,
    deck_next: Vec<VengeanceCard>,
) -> VengeanceState {
    let players = make_players(player_count);
    // Keep total card count at 108 by placing filler cards in discard when tests don't care,
    // or tests that assert exact 108 conservation construct full partitions explicitly.
    let mut deck = deck_next;
    deck.reverse();
    VengeanceState {
        rules,
        players,
        phase: VengeancePhase::Playing,
        round_number: 1,
        round_starter_idx: 0,
        active_player_idx: 0,
        turn_owner_idx: 0,
        needs_initial_starter: false,
        advance_turn_when_idle: false,
        rng_seed: 42,
        shuffle_counter: 1,
        deck,
        discard: Vec::new(),
        lines: vec![Vec::new(); player_count],
        statuses: vec![PlayerRoundStatus::Active; player_count],
        total_scores: vec![0; player_count],
        last_round_deltas: vec![0; player_count],
        pending_stack: Vec::new(),
        flip7_player_idx: None,
        flip7_subtract_target_idx: None,
        last_banner: None,
        last_round_summary: None,
        winner_ids: Vec::new(),
    }
}

/// Moves a specific card out of `state.deck` (or `discard`) onto the top of `state.deck`
/// while strictly preserving the 108-card multiset.
fn stage_next_draw(state: &mut VengeanceState, wanted: VengeanceCard) {
    if let Some(pos) = state.deck.iter().position(|&c| c == wanted) {
        let card = state.deck.remove(pos);
        state.deck.push(card);
    } else if let Some(pos) = state.discard.iter().position(|&c| c == wanted) {
        let card = state.discard.remove(pos);
        state.deck.push(card);
    } else {
        panic!("card {wanted:?} not available in deck or discard");
    }
}

/// Moves a clean 108-card state into an idle Playing state by clearing lines back into the deck
/// without violating the 108-card invariant.
fn clean_full_deck_state(player_count: usize, rules: VengeanceRules) -> VengeanceState {
    let players = make_players(player_count);
    VengeanceState {
        rules,
        players,
        phase: VengeancePhase::Playing,
        round_number: 1,
        round_starter_idx: 0,
        active_player_idx: 0,
        turn_owner_idx: 0,
        needs_initial_starter: false,
        advance_turn_when_idle: false,
        rng_seed: 99,
        shuffle_counter: 1,
        deck: build_standard_deck(),
        discard: Vec::new(),
        lines: vec![Vec::new(); player_count],
        statuses: vec![PlayerRoundStatus::Active; player_count],
        total_scores: vec![0; player_count],
        last_round_deltas: vec![0; player_count],
        pending_stack: Vec::new(),
        flip7_player_idx: None,
        flip7_subtract_target_idx: None,
        last_banner: None,
        last_round_summary: None,
        winner_ids: Vec::new(),
    }
}

#[test]
fn deck_has_exact_108_card_vengeance_breakdown() {
    let deck = build_standard_deck();
    assert_eq!(deck.len(), 108);

    let mut counts: BTreeMap<VengeanceCard, usize> = BTreeMap::new();
    for card in deck {
        *counts.entry(card).or_insert(0) += 1;
    }

    for value in 1..=13u8 {
        let expected = match value {
            7 => 6,
            13 => 12,
            n => n as usize,
        };
        assert_eq!(
            counts
                .get(&VengeanceCard::Number { value })
                .copied()
                .unwrap_or(0),
            expected,
            "unexpected count for number {value}"
        );
    }

    assert_eq!(counts.get(&VengeanceCard::SpecialZero).copied(), Some(1));
    assert_eq!(counts.get(&VengeanceCard::Unlucky7).copied(), Some(1));
    assert_eq!(counts.get(&VengeanceCard::Lucky13).copied(), Some(1));

    for value in [2u8, 4, 6, 8, 10] {
        assert_eq!(
            counts.get(&VengeanceCard::Minus { value }).copied(),
            Some(1)
        );
    }
    assert_eq!(counts.get(&VengeanceCard::Div2).copied(), Some(1));

    for action in [
        VengeanceCard::JustOneMore,
        VengeanceCard::FlipFour,
        VengeanceCard::Swap,
        VengeanceCard::Steal,
        VengeanceCard::Discard,
    ] {
        assert_eq!(counts.get(&action).copied(), Some(2));
    }

    let std_sum: usize = (1..=13usize)
        .map(|v| match v {
            7 => 6,
            13 => 12,
            n => n,
        })
        .sum();
    assert_eq!(std_sum, 89);
}

#[test]
fn descriptor_schema_and_presets_match_spec() {
    let game = Flip7VengeanceGame;
    let desc = game.descriptor();
    assert_eq!(desc.id, GAME_ID);
    assert_eq!(desc.id, "flip7-vengeance");
    assert_eq!(desc.min_players, 2);
    assert_eq!(desc.max_players, 8);
    assert_eq!(desc.card_keys.len(), 28);

    let unique_keys: BTreeSet<&str> = desc.card_keys.iter().map(|k| k.key.as_str()).collect();
    assert_eq!(unique_keys.len(), 28);
    for expected in [
        "back",
        "num_1",
        "num_7",
        "num_13",
        "special_zero",
        "unlucky_7",
        "lucky_13",
        "mod_minus2",
        "mod_minus4",
        "mod_minus6",
        "mod_minus8",
        "mod_minus10",
        "mod_div2",
        "act_just_one_more",
        "act_flip_four",
        "act_swap",
        "act_steal",
        "act_discard",
    ] {
        assert!(unique_keys.contains(expected), "missing key {expected}");
    }

    let presets = built_in_presets();
    assert_eq!(presets.len(), 4);
    let preset_ids: Vec<&str> = presets.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        preset_ids,
        vec![
            "official-vengeance",
            "brutal-mode",
            "quick-revenge",
            "three-round-chaos"
        ]
    );
    for preset in &presets {
        assert!(game.validate_rules(&preset.values).is_ok());
    }

    let schema = rule_schema();
    assert_eq!(schema.len(), 5);
    assert!(game.validate_rules(&desc.default_rules).is_ok());

    let mut bad = desc.default_rules.clone();
    bad.insert("target_score".into(), RuleValue::Int(210)); // not step 25
    assert!(game.validate_rules(&bad).is_err());

    let mut bad_players = make_players(1);
    assert!(
        game.new_match(&bad_players, &desc.default_rules, 1)
            .is_err()
    );
    bad_players = make_players(9);
    assert!(
        game.new_match(&bad_players, &desc.default_rules, 1)
            .is_err()
    );
}

#[test]
fn special_zero_locks_stay_scores_zero_unless_flip7() {
    let game = Flip7VengeanceGame;
    let mut state = clean_full_deck_state(2, VengeanceRules::default());
    // Player 0 hits SpecialZero.
    stage_next_draw(&mut state, VengeanceCard::SpecialZero);
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    assert!(holds_special_zero(&state.lines[0]));

    // Next turn back to p0 after p1 stays.
    game.apply_action(&mut state, &pid(1), VengeanceAction::Stay)
        .unwrap();
    assert_eq!(state.active_player_idx, 0);

    let view = game.project_for_player(&state, Some(&pid(0)));
    assert!(view.can_hit);
    assert!(!view.can_stay);
    assert!(view.players[0].must_hit);
    assert_eq!(view.players[0].status_badge.as_deref(), Some("ZERO LOCK"));

    let err = game.apply_action(&mut state, &pid(0), VengeanceAction::Stay);
    assert!(matches!(err, Err(GameActionError::RuleViolation(_))));

    // Normal mode scoring with SpecialZero + numbers + minus modifier = 0.
    let bd_normal = compute_line_score(
        &[
            VengeanceCard::SpecialZero,
            VengeanceCard::Number { value: 9 },
            VengeanceCard::Number { value: 11 },
            VengeanceCard::Minus { value: 6 },
        ],
        PlayerRoundStatus::Active,
        &VengeanceRules::default(),
        0,
    );
    assert!(bd_normal.zero_locked);
    assert_eq!(bd_normal.round_delta, 0);

    // Brutal mode keeps negative modifiers subtracted even when zero-locked.
    let brutal = VengeanceRules {
        brutal_mode: true,
        ..VengeanceRules::default()
    };
    let bd_brutal = compute_line_score(
        &[
            VengeanceCard::SpecialZero,
            VengeanceCard::Number { value: 9 },
            VengeanceCard::Minus { value: 6 },
        ],
        PlayerRoundStatus::Active,
        &brutal,
        0,
    );
    assert!(bd_brutal.zero_locked);
    assert_eq!(bd_brutal.round_delta, -6);

    // Achieving Flip 7 WITH SpecialZero unlocks the full score + bonus!
    for v in 1..=6u8 {
        stage_next_draw(&mut state, VengeanceCard::Number { value: v });
        game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
            .unwrap();
    }
    assert_eq!(state.phase, VengeancePhase::RoundEnd);
    let summary = state.last_round_summary.as_ref().unwrap();
    assert_eq!(summary.flip7_player_id.as_ref(), Some(&pid(0)));
    let p0_res = &summary.player_results[0];
    assert!(!p0_res.zero_locked);
    assert_eq!(p0_res.number_sum, 21);
    assert_eq!(p0_res.flip7_bonus_delta, 15);
    assert_eq!(p0_res.round_delta, 36);
    assert_eq!(total_cards_in_game(&state), 108);
}

#[test]
fn unlucky_7_wipes_line_prevents_bust_on_draw_and_busts_on_later_7() {
    let game = Flip7VengeanceGame;
    let mut state = clean_full_deck_state(2, VengeanceRules::default());

    // Give p0: regular 7, SpecialZero, and Minus 10 directly by drawing/assigning.
    stage_next_draw(&mut state, VengeanceCard::Number { value: 7 });
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    game.apply_action(&mut state, &pid(1), VengeanceAction::Stay)
        .unwrap();

    stage_next_draw(&mut state, VengeanceCard::SpecialZero);
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();

    stage_next_draw(&mut state, VengeanceCard::Minus { value: 10 });
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    game.apply_action(
        &mut state,
        &pid(0),
        VengeanceAction::AssignModifier {
            target_player: pid(0),
        },
    )
    .unwrap();
    assert_eq!(state.lines[0].len(), 3);

    // Drawing Unlucky 7 MUST NOT bust even though p0 already holds a 7,
    // and discards every other number & modifier in p0's line!
    stage_next_draw(&mut state, VengeanceCard::Unlucky7);
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    assert_eq!(state.statuses[0], PlayerRoundStatus::Active);
    assert_eq!(state.lines[0], vec![VengeanceCard::Unlucky7]);
    assert!(holds_unlucky_7(&state.lines[0]));
    assert!(!holds_special_zero(&state.lines[0]));
    assert_eq!(state.discard.len(), 3);
    assert_eq!(total_cards_in_game(&state), 108);

    // Later drawing a regular 7 MUST bust p0 (duplicate 7).
    stage_next_draw(&mut state, VengeanceCard::Number { value: 7 });
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    assert_eq!(state.statuses[0], PlayerRoundStatus::Busted);
    assert_eq!(state.phase, VengeancePhase::RoundEnd);
    assert_eq!(total_cards_in_game(&state), 108);
}

#[test]
fn lucky_13_pairs_with_regular_13_and_counts_as_two_unique_numbers() {
    let game = Flip7VengeanceGame;
    let mut state = clean_full_deck_state(2, VengeanceRules::default());

    stage_next_draw(&mut state, VengeanceCard::Number { value: 13 });
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    game.apply_action(&mut state, &pid(1), VengeanceAction::Stay)
        .unwrap();

    stage_next_draw(&mut state, VengeanceCard::Lucky13);
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();

    assert_eq!(state.statuses[0], PlayerRoundStatus::Active);
    assert!(holds_lucky_13(&state.lines[0]));
    assert_eq!(unique_number_count(&state.lines[0]), 2);
    let view = game.project_for_player(&state, Some(&pid(0)));
    assert_eq!(view.players[0].projected_round_score, 26);
    assert_eq!(view.players[0].status_badge.as_deref(), Some("LUCKY 13"));

    // Drawing a second regular 13 still busts.
    stage_next_draw(&mut state, VengeanceCard::Number { value: 13 });
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    assert_eq!(state.statuses[0], PlayerRoundStatus::Busted);
    assert_eq!(total_cards_in_game(&state), 108);

    // Reverse order: Lucky 13 first, then 13, then 5 more numbers => Flip 7!
    let mut state2 = clean_full_deck_state(2, VengeanceRules::default());
    stage_next_draw(&mut state2, VengeanceCard::Lucky13);
    game.apply_action(&mut state2, &pid(0), VengeanceAction::Hit)
        .unwrap();
    game.apply_action(&mut state2, &pid(1), VengeanceAction::Stay)
        .unwrap();
    for card in [
        VengeanceCard::Number { value: 13 },
        VengeanceCard::Number { value: 1 },
        VengeanceCard::Number { value: 2 },
        VengeanceCard::Number { value: 3 },
        VengeanceCard::Number { value: 4 },
        VengeanceCard::Number { value: 5 },
    ] {
        stage_next_draw(&mut state2, card);
        game.apply_action(&mut state2, &pid(0), VengeanceAction::Hit)
            .unwrap();
    }
    assert_eq!(state2.phase, VengeancePhase::RoundEnd);
    assert_eq!(state2.statuses[0], PlayerRoundStatus::Flip7);
    assert_eq!(
        state2.last_round_summary.as_ref().unwrap().player_results[0].round_delta,
        13 + 13 + 1 + 2 + 3 + 4 + 5 + 15
    );
}

#[test]
fn negative_modifier_scoring_order_and_normal_vs_brutal_targeting() {
    // Scoring order: sum(numbers) -> div2 (floor/trunc) -> minus modifiers -> flip7 bonus.
    let normal = VengeanceRules::default();
    let bd = compute_line_score(
        &[
            VengeanceCard::Number { value: 2 },
            VengeanceCard::Number { value: 3 },
            VengeanceCard::Div2,
            VengeanceCard::Minus { value: 4 },
        ],
        PlayerRoundStatus::Stayed,
        &normal,
        0,
    );
    assert_eq!(bd.number_sum, 5);
    assert!(bd.had_div2);
    assert_eq!(bd.minus_total, 4);
    assert_eq!(bd.round_delta, 5 / 2 - 4); // 2 - 4 = -2

    let bd_flip7 = compute_line_score(
        &[
            VengeanceCard::Number { value: 1 },
            VengeanceCard::Number { value: 2 },
            VengeanceCard::Number { value: 3 },
            VengeanceCard::Number { value: 4 },
            VengeanceCard::Number { value: 5 },
            VengeanceCard::Number { value: 6 },
            VengeanceCard::Number { value: 8 },
            VengeanceCard::Div2,
            VengeanceCard::Minus { value: 6 },
        ],
        PlayerRoundStatus::Flip7,
        &normal,
        15,
    );
    // (29 / 2) - 6 + 15 = 14 - 6 + 15 = 23
    assert_eq!(bd_flip7.round_delta, 23);

    // Normal mode rejects targeting busted player; allows targeting stayed player;
    // when self is the only eligible target, must keep it.
    let game = Flip7VengeanceGame;
    let mut state = clean_full_deck_state(3, normal);
    state.statuses[1] = PlayerRoundStatus::Busted;
    state.statuses[2] = PlayerRoundStatus::Stayed;
    stage_next_draw(&mut state, VengeanceCard::Div2);
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    let prompt = game
        .project_for_player(&state, Some(&pid(0)))
        .pending_prompt
        .unwrap();
    assert_eq!(prompt.kind, PendingPromptKind::AssignModifier);
    assert_eq!(prompt.valid_players, vec![pid(0), pid(2)]);

    let err = game.apply_action(
        &mut state,
        &pid(0),
        VengeanceAction::AssignModifier {
            target_player: pid(1),
        },
    );
    assert!(matches!(err, Err(GameActionError::InvalidTarget(_))));

    game.apply_action(
        &mut state,
        &pid(0),
        VengeanceAction::AssignModifier {
            target_player: pid(2),
        },
    )
    .unwrap();
    assert!(state.lines[2].contains(&VengeanceCard::Div2));

    // Only p0 eligible now -> must keep modifier on self!
    state.statuses[2] = PlayerRoundStatus::Busted;
    stage_next_draw(&mut state, VengeanceCard::Minus { value: 8 });
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    let prompt = game
        .project_for_player(&state, Some(&pid(0)))
        .pending_prompt
        .unwrap();
    assert_eq!(prompt.valid_players, vec![pid(0)]);
    assert!(
        game.apply_action(
            &mut state,
            &pid(0),
            VengeanceAction::AssignModifier {
                target_player: pid(1),
            }
        )
        .is_err()
    );
    game.apply_action(
        &mut state,
        &pid(0),
        VengeanceAction::AssignModifier {
            target_player: pid(0),
        },
    )
    .unwrap();
    assert!(state.lines[0].contains(&VengeanceCard::Minus { value: 8 }));
    // Normal mode clamps total score at 0 (does not drop below 0).
    game.apply_action(&mut state, &pid(0), VengeanceAction::Stay)
        .unwrap();
    assert_eq!(state.total_scores[0], 0);
}

#[test]
fn brutal_mode_negative_scores_busted_targeting_and_flip7_sabotage() {
    let game = Flip7VengeanceGame;
    let brutal = VengeanceRules {
        brutal_mode: true,
        flip7_bonus: 15,
        ..VengeanceRules::default()
    };
    let mut state = clean_full_deck_state(2, brutal);
    state.statuses[1] = PlayerRoundStatus::Busted;

    // Can slap Minus 10 directly onto busted Player 1!
    stage_next_draw(&mut state, VengeanceCard::Minus { value: 10 });
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    game.apply_action(
        &mut state,
        &pid(0),
        VengeanceAction::AssignModifier {
            target_player: pid(1),
        },
    )
    .unwrap();
    assert!(state.lines[1].contains(&VengeanceCard::Minus { value: 10 }));

    // Player 0 hits Flip 7 and chooses -15 on busted Player 1!
    for v in 1..=7u8 {
        stage_next_draw(&mut state, VengeanceCard::Number { value: v });
        game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
            .unwrap();
    }
    let prompt = game
        .project_for_player(&state, Some(&pid(0)))
        .pending_prompt
        .unwrap();
    assert_eq!(prompt.kind, PendingPromptKind::Flip7Bonus);
    assert_eq!(prompt.bonus_amount, Some(15));
    assert_eq!(prompt.valid_players, vec![pid(1)]);

    // Reject targeting self with subtract_target.
    assert!(
        game.apply_action(
            &mut state,
            &pid(0),
            VengeanceAction::ResolveFlip7Bonus {
                subtract_target: Some(pid(0)),
            }
        )
        .is_err()
    );

    game.apply_action(
        &mut state,
        &pid(0),
        VengeanceAction::ResolveFlip7Bonus {
            subtract_target: Some(pid(1)),
        },
    )
    .unwrap();
    assert_eq!(state.phase, VengeancePhase::RoundEnd);
    assert_eq!(state.total_scores[0], 28); // 1+2+3+4+5+6+7, NO +15 self bonus
    assert_eq!(state.total_scores[1], -25); // -10 modifier + -15 Flip 7 strike!
    assert_eq!(total_cards_in_game(&state), 108);

    // Table scene standings sorted descending with negative score intact.
    let scene = game.project_table_scene(&state);
    assert_eq!(scene.standings[0].player_id, pid(0));
    assert_eq!(scene.standings[0].score, 28);
    assert_eq!(scene.standings[1].player_id, pid(1));
    assert_eq!(scene.standings[1].score, -25);
}

#[test]
fn action_just_one_more_can_reactivate_stayed_player_with_zero() {
    let game = Flip7VengeanceGame;
    let mut state = clean_full_deck_state(2, VengeanceRules::default());
    let num12_pos = state
        .deck
        .iter()
        .position(|&c| c == VengeanceCard::Number { value: 12 })
        .unwrap();
    state.statuses[1] = PlayerRoundStatus::Stayed;
    state.lines[1] = vec![state.deck.remove(num12_pos)];

    // Next draws: JustOneMore first, then SpecialZero.
    stage_next_draw(&mut state, VengeanceCard::SpecialZero);
    stage_next_draw(&mut state, VengeanceCard::JustOneMore);

    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    let prompt = game
        .project_for_player(&state, Some(&pid(0)))
        .pending_prompt
        .unwrap();
    assert_eq!(prompt.kind, PendingPromptKind::AssignActionTarget);
    assert!(prompt.valid_players.contains(&pid(1)));

    game.apply_action(
        &mut state,
        &pid(0),
        VengeanceAction::AssignActionTarget {
            target_player: pid(1),
        },
    )
    .unwrap();
    assert!(holds_special_zero(&state.lines[1]));
    assert_eq!(state.statuses[1], PlayerRoundStatus::Active);
    assert_eq!(total_cards_in_game(&state), 108);
}

#[test]
fn action_flip_four_queues_nested_modifier_and_stops_on_bust() {
    let game = Flip7VengeanceGame;
    let mut state = clean_full_deck_state(2, VengeanceRules::default());

    // Push in reverse draw order: FlipFour, then 5, Minus4, 5 (busts on flip #3), 9 (never drawn!).
    for card in [
        VengeanceCard::Number { value: 9 },
        VengeanceCard::Number { value: 5 },
        VengeanceCard::Minus { value: 4 },
        VengeanceCard::Number { value: 5 },
        VengeanceCard::FlipFour,
    ] {
        stage_next_draw(&mut state, card);
    }

    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    game.apply_action(
        &mut state,
        &pid(0),
        VengeanceAction::AssignActionTarget {
            target_player: pid(1),
        },
    )
    .unwrap();

    // Flip #1 gave p1 a 5; Flip #2 gave p1 Minus 4 (paused with 2 forced draws left!).
    assert_eq!(state.lines[1], vec![VengeanceCard::Number { value: 5 }]);
    let prompt = game
        .project_for_player(&state, Some(&pid(1)))
        .pending_prompt
        .unwrap();
    assert_eq!(prompt.kind, PendingPromptKind::AssignModifier);
    assert_eq!(prompt.actor_id, pid(1));
    assert_eq!(prompt.forced_draws_remaining, 2);

    // Player 1 slaps Minus 4 onto Player 0. Remaining forced draws resume:
    // Flip #3 gives p1 duplicate 5 -> BUSTED! Flip #4 (9) is cancelled!
    game.apply_action(
        &mut state,
        &pid(1),
        VengeanceAction::AssignModifier {
            target_player: pid(0),
        },
    )
    .unwrap();
    assert_eq!(state.statuses[1], PlayerRoundStatus::Busted);
    assert_eq!(
        state.lines[1],
        vec![
            VengeanceCard::Number { value: 5 },
            VengeanceCard::Number { value: 5 }
        ]
    );
    assert!(state.lines[0].contains(&VengeanceCard::Minus { value: 4 }));
    assert_eq!(state.deck.last(), Some(&VengeanceCard::Number { value: 9 }));
    assert_eq!(total_cards_in_game(&state), 108);
}

#[test]
fn action_swap_steal_and_discard_work_and_conserve_cards() {
    let game = Flip7VengeanceGame;
    let mut state = clean_full_deck_state(2, VengeanceRules::default());

    // Give p0 a SpecialZero and p1 a Lucky13 & 10.
    let take = |s: &mut VengeanceState, card: VengeanceCard| {
        let pos = s.deck.iter().position(|&c| c == card).unwrap();
        s.deck.remove(pos)
    };
    let zero = take(&mut state, VengeanceCard::SpecialZero);
    let lucky13 = take(&mut state, VengeanceCard::Lucky13);
    let num10 = take(&mut state, VengeanceCard::Number { value: 10 });
    state.lines[0].push(zero);
    state.lines[1].push(lucky13);
    state.lines[1].push(num10);

    // SWAP p0[0] (SpecialZero) with p1[0] (Lucky13).
    stage_next_draw(&mut state, VengeanceCard::Swap);
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    // Reject same-player swap.
    assert!(
        game.apply_action(
            &mut state,
            &pid(0),
            VengeanceAction::ResolveSwap {
                player_a: pid(1),
                card_a_idx: 0,
                player_b: pid(1),
                card_b_idx: 1,
            }
        )
        .is_err()
    );
    game.apply_action(
        &mut state,
        &pid(0),
        VengeanceAction::ResolveSwap {
            player_a: pid(0),
            card_a_idx: 0,
            player_b: pid(1),
            card_b_idx: 0,
        },
    )
    .unwrap();
    assert_eq!(state.lines[0], vec![VengeanceCard::Lucky13]);
    assert_eq!(
        state.lines[1],
        vec![
            VengeanceCard::Number { value: 10 },
            VengeanceCard::SpecialZero
        ]
    );
    assert_eq!(total_cards_in_game(&state), 108);

    // STEAL p0[0] (Lucky13) by p1.
    stage_next_draw(&mut state, VengeanceCard::Steal);
    game.apply_action(&mut state, &pid(1), VengeanceAction::Hit)
        .unwrap();
    assert!(
        game.apply_action(
            &mut state,
            &pid(1),
            VengeanceAction::ResolveSteal {
                target_player: pid(1),
                card_idx: 0,
            }
        )
        .is_err()
    );
    game.apply_action(
        &mut state,
        &pid(1),
        VengeanceAction::ResolveSteal {
            target_player: pid(0),
            card_idx: 0,
        },
    )
    .unwrap();
    assert!(state.lines[0].is_empty());
    assert!(state.lines[1].contains(&VengeanceCard::Lucky13));
    assert_eq!(total_cards_in_game(&state), 108);

    // DISCARD allows p0 to discard p1's Lucky13 (card_idx 2).
    stage_next_draw(&mut state, VengeanceCard::Discard);
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    let lucky_idx = state.lines[1]
        .iter()
        .position(|&c| c == VengeanceCard::Lucky13)
        .unwrap();
    game.apply_action(
        &mut state,
        &pid(0),
        VengeanceAction::ResolveDiscard {
            target_player: pid(1),
            card_idx: lucky_idx,
        },
    )
    .unwrap();
    assert!(!state.lines[1].contains(&VengeanceCard::Lucky13));
    assert!(state.discard.contains(&VengeanceCard::Lucky13));
    assert_eq!(total_cards_in_game(&state), 108);
}

#[test]
fn zero_target_actions_auto_discard_without_softlock() {
    let game = Flip7VengeanceGame;
    let mut state = clean_full_deck_state(2, VengeanceRules::default());

    for action_card in [
        VengeanceCard::Steal,
        VengeanceCard::Swap,
        VengeanceCard::Discard,
    ] {
        stage_next_draw(&mut state, action_card);
        let active = pid(state.active_player_idx);
        game.apply_action(&mut state, &active, VengeanceAction::Hit)
            .unwrap();
        assert!(
            state.pending_stack.is_empty(),
            "{action_card:?} should auto-discard when no valid targets exist"
        );
        assert!(state.discard.contains(&action_card));
        assert_eq!(total_cards_in_game(&state), 108);
    }

    // Even when only player 0 has a card, Swap & Steal still auto-discard on player 0's hit.
    state.active_player_idx = 0;
    state.turn_owner_idx = 0;
    state.lines[0].push(state.deck.pop().unwrap());
    stage_next_draw(&mut state, VengeanceCard::Swap);
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    assert!(state.pending_stack.is_empty());
    assert_eq!(total_cards_in_game(&state), 108);

    // Force-test deck exhaustion safety cleanly.
    let mut empty = controlled_state(2, VengeanceRules::default(), vec![]);
    let events = game
        .apply_action(&mut empty, &pid(0), VengeanceAction::Hit)
        .unwrap();
    assert_eq!(empty.phase, VengeancePhase::RoundEnd);
    assert!(empty.last_round_summary.as_ref().unwrap().deck_exhausted);
    assert!(!events.is_empty());
}

#[test]
fn views_never_expose_deck_order_and_serde_round_trips() {
    let game = Flip7VengeanceGame;
    let players = make_players(4);
    let state = game
        .new_match(&players, &game.descriptor().default_rules, 12345)
        .unwrap();

    let pview = game.project_for_player(&state, Some(&pid(0)));
    let tv_view = game.project_for_tv(&state);
    let scene = game.project_table_scene(&state);

    let pjson = serde_json::to_string(&pview).unwrap();
    let tvjson = serde_json::to_string(&tv_view).unwrap();
    assert!(!pjson.contains("\"deck\""));
    assert!(!tvjson.contains("\"deck\""));

    let pback: VengeancePlayerView = serde_json::from_str(&pjson).unwrap();
    let tvback: VengeanceTvView = serde_json::from_str(&tvjson).unwrap();
    let sback: TableSceneSpec =
        serde_json::from_str(&serde_json::to_string(&scene).unwrap()).unwrap();
    assert_eq!(pback, pview);
    assert_eq!(tvback, tv_view);
    assert_eq!(sback, scene);

    for seat in &scene.seats {
        assert_eq!(seat.layout, SeatCardLayout::Row);
    }

    let actions = vec![
        VengeanceAction::Hit,
        VengeanceAction::Stay,
        VengeanceAction::AssignModifier {
            target_player: pid(1),
        },
        VengeanceAction::AssignActionTarget {
            target_player: pid(2),
        },
        VengeanceAction::ResolveSwap {
            player_a: pid(0),
            card_a_idx: 0,
            player_b: pid(1),
            card_b_idx: 2,
        },
        VengeanceAction::ResolveSteal {
            target_player: pid(3),
            card_idx: 1,
        },
        VengeanceAction::ResolveDiscard {
            target_player: pid(2),
            card_idx: 0,
        },
        VengeanceAction::ResolveFlip7Bonus {
            subtract_target: Some(pid(1)),
        },
        VengeanceAction::ResolveFlip7Bonus {
            subtract_target: None,
        },
    ];
    for action in actions {
        let json = serde_json::to_string(&action).unwrap();
        let back: VengeanceAction = serde_json::from_str(&json).unwrap();
        assert_eq!(back, action);
    }
}

#[test]
fn pending_evil_card_appears_in_table_scene_center_cards() {
    let game = Flip7VengeanceGame;
    let mut state = clean_full_deck_state(2, VengeanceRules::default());
    stage_next_draw(&mut state, VengeanceCard::Minus { value: 10 });
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();

    let scene = game.project_table_scene(&state);
    assert_eq!(scene.center_cards.len(), 1);
    assert_eq!(scene.center_cards[0].card_key, "mod_minus10");
    assert_eq!(scene.phase_label, "ASSIGN PENALTY");
    assert!(scene.banner_text.is_some());
}

#[test]
fn fuzz_200_deterministic_bot_games_across_players_and_presets() {
    let game = Flip7VengeanceGame;
    let presets = built_in_presets();

    let mut total_rounds = 0usize;
    let mut total_actions = 0usize;
    let mut total_flip7s = 0usize;
    let mut total_reshuffles = 0u64;
    let mut saw_negative_score = false;
    let mut min_final_score = i32::MAX;
    let mut max_final_score = i32::MIN;
    let mut deterministic_check: Option<(Vec<i32>, Vec<PlayerId>)> = None;

    for game_idx in 0..200usize {
        let player_count = 2 + (game_idx % 7); // 2..=8 players
        let preset = &presets[game_idx % presets.len()];
        let seed = 0xDEAD_BEEF_0000_0000u64 ^ (game_idx as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let players = make_players(player_count);
        let mut state = game.new_match(&players, &preset.values, seed).unwrap();
        assert_eq!(total_cards_in_game(&state), 108);

        let mut steps = 0usize;
        let mut rounds_played = 1usize;

        while !game.is_match_over(&state) {
            steps += 1;
            assert!(
                steps <= 25_000,
                "game {game_idx} ({player_count}p, {}) exceeded step limit at round {}",
                preset.id,
                state.round_number
            );

            if state.phase == VengeancePhase::RoundEnd {
                if let Some(ref s) = state.last_round_summary
                    && s.flip7_player_id.is_some()
                {
                    total_flip7s += 1;
                }
                if state.total_scores.iter().any(|&sc| sc < 0) {
                    saw_negative_score = true;
                }
                total_reshuffles += state.shuffle_counter.saturating_sub(1);
                let round_seed = seed.wrapping_add((rounds_played as u64) * 1_000_003);
                game.start_next_round(&mut state, round_seed).unwrap();
                rounds_played += 1;
                assert_eq!(total_cards_in_game(&state), 108);
                continue;
            }

            let actor_id = state.players[state.active_player_idx].id.clone();
            let action = game
                .bot_decide(&mut state, &actor_id, seed ^ (steps as u64))
                .unwrap_or_else(|| {
                    panic!(
                        "bot returned None in game {game_idx} step {steps} phase {:?} pending {:?}",
                        state.phase, state.pending_stack
                    )
                });
            game.apply_action(&mut state, &actor_id, action)
                .unwrap_or_else(|e| {
                    panic!("bot submitted illegal action in game {game_idx} step {steps}: {e}")
                });
            total_actions += 1;
            assert_eq!(
                total_cards_in_game(&state),
                108,
                "card conservation violated in game {game_idx} step {steps}"
            );
        }

        if let Some(ref s) = state.last_round_summary
            && s.flip7_player_id.is_some()
        {
            total_flip7s += 1;
        }
        total_reshuffles += state.shuffle_counter.saturating_sub(1);
        total_rounds += rounds_played;
        for &sc in &state.total_scores {
            if sc < 0 {
                saw_negative_score = true;
            }
            min_final_score = min_final_score.min(sc);
            max_final_score = max_final_score.max(sc);
            if !state.rules.brutal_mode {
                assert!(sc >= 0, "normal mode score went negative: {sc}");
            }
        }
        assert!(!state.winner_ids.is_empty());

        if game_idx == 0 {
            deterministic_check = Some((state.total_scores.clone(), state.winner_ids.clone()));
        }
    }

    // Re-run game 0 to assert exact determinism.
    let preset0 = &presets[0];
    let seed0 = 0xDEAD_BEEF_0000_0000u64;
    let mut replay = game
        .new_match(&make_players(2), &preset0.values, seed0)
        .unwrap();
    let mut steps = 0usize;
    let mut rounds_played = 1usize;
    while !game.is_match_over(&replay) {
        steps += 1;
        if replay.phase == VengeancePhase::RoundEnd {
            let round_seed = seed0.wrapping_add((rounds_played as u64) * 1_000_003);
            game.start_next_round(&mut replay, round_seed).unwrap();
            rounds_played += 1;
            continue;
        }
        let actor_id = replay.players[replay.active_player_idx].id.clone();
        let action = game
            .bot_decide(&mut replay, &actor_id, seed0 ^ (steps as u64))
            .unwrap();
        game.apply_action(&mut replay, &actor_id, action).unwrap();
    }
    assert_eq!(
        Some((replay.total_scores, replay.winner_ids)),
        deterministic_check
    );

    assert!(
        saw_negative_score,
        "expected Brutal Mode fuzz games to hit negative scores"
    );
    println!(
        "FUZZ_METRICS games=200 rounds={total_rounds} actions={total_actions} flip7s={total_flip7s} reshuffles={total_reshuffles} min_score={min_final_score} max_score={max_final_score}"
    );
}

#[test]
fn reshuffles_discard_into_deck_and_handles_self_discard_and_unlucky_swap() {
    let game = Flip7VengeanceGame;
    let mut state = clean_full_deck_state(2, VengeanceRules::default());
    // Move entire deck into discard except keep nothing in deck; Hit must reshuffle cleanly.
    state.discard = std::mem::take(&mut state.deck);
    let events = game
        .apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    assert!(events.iter().any(|e| e.summary.contains("Reshuffled")));
    assert_eq!(state.shuffle_counter, 2);
    assert_eq!(total_cards_in_game(&state), 108);

    // Self-discard of SpecialZero frees player from Zero Lock.
    let mut s = clean_full_deck_state(2, VengeanceRules::default());
    let zero_pos = s
        .deck
        .iter()
        .position(|&c| c == VengeanceCard::SpecialZero)
        .unwrap();
    let zero = s.deck.remove(zero_pos);
    s.lines[0].push(zero);
    stage_next_draw(&mut s, VengeanceCard::Discard);
    game.apply_action(&mut s, &pid(0), VengeanceAction::Hit)
        .unwrap();
    game.apply_action(
        &mut s,
        &pid(0),
        VengeanceAction::ResolveDiscard {
            target_player: pid(0),
            card_idx: 0,
        },
    )
    .unwrap();
    assert!(!holds_special_zero(&s.lines[0]));
    assert!(s.discard.contains(&VengeanceCard::SpecialZero));
    assert_eq!(total_cards_in_game(&s), 108);

    // Swapping Unlucky 7 into opponent's line wipes their line cleanly.
    let mut s2 = clean_full_deck_state(2, VengeanceRules::default());
    let u7_pos = s2
        .deck
        .iter()
        .position(|&c| c == VengeanceCard::Unlucky7)
        .unwrap();
    let u7 = s2.deck.remove(u7_pos);
    let n12_pos = s2
        .deck
        .iter()
        .position(|&c| c == VengeanceCard::Number { value: 12 })
        .unwrap();
    let n12 = s2.deck.remove(n12_pos);
    let n11_pos = s2
        .deck
        .iter()
        .position(|&c| c == VengeanceCard::Number { value: 11 })
        .unwrap();
    let n11 = s2.deck.remove(n11_pos);
    s2.lines[0].push(u7);
    s2.lines[1].push(n12);
    s2.lines[1].push(n11);

    stage_next_draw(&mut s2, VengeanceCard::Swap);
    game.apply_action(&mut s2, &pid(0), VengeanceAction::Hit)
        .unwrap();
    game.apply_action(
        &mut s2,
        &pid(0),
        VengeanceAction::ResolveSwap {
            player_a: pid(0),
            card_a_idx: 0,
            player_b: pid(1),
            card_b_idx: 0,
        },
    )
    .unwrap();
    assert_eq!(s2.lines[0], vec![VengeanceCard::Number { value: 12 }]);
    assert_eq!(s2.lines[1], vec![VengeanceCard::Unlucky7]);
    assert!(s2.discard.contains(&VengeanceCard::Number { value: 11 }));
    assert_eq!(total_cards_in_game(&s2), 108);
}

#[test]
fn pending_brutal_flip7_clears_nested_tasks_to_discard_preserving_108_cards() {
    let game = Flip7VengeanceGame;
    let brutal = VengeanceRules {
        brutal_mode: true,
        flip7_bonus: 15,
        ..VengeanceRules::default()
    };
    let mut state = clean_full_deck_state(2, brutal);
    for v in 1..=6u8 {
        let pos = state
            .deck
            .iter()
            .position(|&c| c == VengeanceCard::Number { value: v })
            .unwrap();
        let c = state.deck.remove(pos);
        state.lines[0].push(c);
    }
    // Give p0 a ForcedDraw chain that triggers Flip 7 on draw #1 with draws #2..#4 still queued.
    stage_next_draw(&mut state, VengeanceCard::Number { value: 7 });
    stage_next_draw(&mut state, VengeanceCard::FlipFour);
    game.apply_action(&mut state, &pid(0), VengeanceAction::Hit)
        .unwrap();
    game.apply_action(
        &mut state,
        &pid(0),
        VengeanceAction::AssignActionTarget {
            target_player: pid(0),
        },
    )
    .unwrap();
    assert_eq!(
        game.project_for_player(&state, Some(&pid(0)))
            .pending_prompt
            .unwrap()
            .kind,
        PendingPromptKind::Flip7Bonus
    );
    assert_eq!(total_cards_in_game(&state), 108);
    game.apply_action(
        &mut state,
        &pid(0),
        VengeanceAction::ResolveFlip7Bonus {
            subtract_target: None,
        },
    )
    .unwrap();
    assert_eq!(state.phase, VengeancePhase::RoundEnd);
    assert_eq!(state.total_scores[0], 28 + 15);
    assert_eq!(total_cards_in_game(&state), 108);
}
