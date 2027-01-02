use game_cabo::{
    CaboAction, CaboEndMode, CaboGame, CaboPhase, CaboPlayerView, CaboRules, CaboState, CaboTvView,
    CardAbility, CardState, TurnStage, build_standard_deck, built_in_presets, card_ability,
    rule_schema,
};
use platform_core::{
    AvatarId, GameActionError, GameModule, PlayerId, PlayerInfo, PlayerRole, RevealReason,
    RuleValue, SfxCue, validate_rules_against_schema,
};
use std::collections::BTreeMap;

fn make_players(count: usize) -> Vec<PlayerInfo> {
    (0..count)
        .map(|i| PlayerInfo {
            id: PlayerId::from(format!("p{i}").as_str()),
            name: format!("Player {i}"),
            avatar: AvatarId(i as u8),
            avatar_profile: platform_core::PlayerAvatar::default(),
            is_host: i == 0,
            is_bot: true,
            connected: true,
            role: PlayerRole::Player,
        })
        .collect()
}

fn pid(idx: usize) -> PlayerId {
    PlayerId::from(format!("p{idx}").as_str())
}

fn complete_initial_peeks(game: &CaboGame, state: &mut CaboState) {
    let count = state.players.len();
    for i in 0..count {
        let p = pid(i);
        let ev0 = game
            .apply_action(state, &p, CaboAction::InitialPeek { slot_index: 0 })
            .expect("peek 0");
        assert_eq!(
            ev0[0]
                .private_reveal
                .as_ref()
                .map(|r| (&r.recipient, r.reason)),
            Some((&p, RevealReason::InitialPeek))
        );
        game.apply_action(state, &p, CaboAction::InitialPeek { slot_index: 1 })
            .expect("peek 1");
        game.apply_action(state, &p, CaboAction::ConfirmReady)
            .expect("confirm ready");
    }
    assert_eq!(state.phase, CaboPhase::Playing);
}

fn assert_card_conservation(state: &CaboState) {
    let in_hands: usize = state.hands.iter().map(Vec::len).sum();
    let drawn = usize::from(state.drawn_card.is_some());
    let total = state.deck.len() + state.discard.len() + drawn + in_hands;
    assert_eq!(
        total,
        52,
        "card conservation violated: deck={}, discard={}, drawn={drawn}, hands={in_hands}",
        state.deck.len(),
        state.discard.len()
    );
}

fn assert_no_hidden_leaks(game: &CaboGame, state: &CaboState) {
    let active_id = &state.players[state.active_player_idx].id;

    for player in &state.players {
        let view = game.project_for_player(state, Some(&player.id));
        if state.phase == CaboPhase::InitialPeek || state.phase == CaboPhase::Playing {
            for tv_player in &view.players {
                for slot in &tv_player.cards {
                    if !slot.face_up {
                        assert_eq!(
                            slot.value, None,
                            "hidden card leaked to player {} for owner {}",
                            player.id, tv_player.id
                        );
                    }
                }
            }
        }
        if &player.id != active_id {
            assert_eq!(
                view.drawn_card, None,
                "drawn card leaked to non-active player {}",
                player.id
            );
        }
    }

    let spec_view = game.project_for_player(state, None);
    assert_eq!(spec_view.drawn_card, None, "drawn card leaked to spectator");
    if state.phase == CaboPhase::InitialPeek || state.phase == CaboPhase::Playing {
        for tv_player in &spec_view.players {
            for slot in &tv_player.cards {
                if !slot.face_up {
                    assert_eq!(slot.value, None, "hidden card leaked to spectator");
                }
            }
        }
    }

    let tv_view = game.project_for_tv(state);
    if state.phase == CaboPhase::InitialPeek || state.phase == CaboPhase::Playing {
        for tv_player in &tv_view.players {
            for slot in &tv_player.cards {
                if !slot.face_up {
                    assert_eq!(slot.value, None, "hidden card leaked to TV");
                }
            }
        }
    }
    if !state.drawn_from_discard {
        assert_eq!(
            tv_view.drawn_discard_card, None,
            "deck-drawn card leaked to TV"
        );
    }
}

#[test]
fn deck_has_exact_52_official_cards() {
    let deck = build_standard_deck();
    assert_eq!(deck.len(), 52);
    assert_eq!(deck.iter().filter(|&&c| c == 0).count(), 2);
    for v in 1..=12u8 {
        assert_eq!(
            deck.iter().filter(|&&c| c == v).count(),
            4,
            "expected 4 copies of {v}"
        );
    }
    assert_eq!(deck.iter().filter(|&&c| c == 13).count(), 2);
}

#[test]
fn card_ability_mapping_matches_2nd_edition() {
    for v in 0..=6u8 {
        assert_eq!(card_ability(v), None);
    }
    assert_eq!(card_ability(7), Some(CardAbility::PeekOwn));
    assert_eq!(card_ability(8), Some(CardAbility::PeekOwn));
    assert_eq!(card_ability(9), Some(CardAbility::SpyOther));
    assert_eq!(card_ability(10), Some(CardAbility::SpyOther));
    assert_eq!(card_ability(11), Some(CardAbility::Swap));
    assert_eq!(card_ability(12), Some(CardAbility::Swap));
    assert_eq!(card_ability(13), None);
}

#[test]
fn rules_schema_presets_and_validation() {
    let game = CaboGame;
    let schema = rule_schema();
    let presets = built_in_presets();
    assert_eq!(presets.len(), 4);

    let expected_ids = [
        "official-2nd-ed",
        "quick-party",
        "three-round-blitz",
        "high-stakes",
    ];
    for id in expected_ids {
        let preset = presets
            .iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| panic!("missing preset {id}"));
        assert!(preset.built_in);
        assert_eq!(preset.game_id, "cabo");
        assert!(validate_rules_against_schema(&schema, &preset.values).is_ok());
        assert!(game.validate_rules(&preset.values).is_ok());
        let parsed = CaboRules::from_map(&preset.values).expect("parse preset");
        assert_eq!(parsed.to_map(), preset.values);
    }

    let high_stakes = CaboRules::from_map(&presets[3].values).unwrap();
    assert_eq!(high_stakes.target_score, 150);
    assert_eq!(high_stakes.cabo_fail_penalty, 20);
    assert!(high_stakes.exact_reset_enabled);
    assert_eq!(high_stakes.exact_reset_target, 75);
    assert_eq!(high_stakes.max_resets_per_game, 2);

    // Verify visibility hints.
    let vis_of = |key: &str| {
        schema
            .iter()
            .find(|f| f.key == key)
            .unwrap()
            .visible_when
            .as_ref()
            .map(|c| (c.key.as_str(), c.equals.clone()))
    };
    for key in [
        "target_score",
        "exact_reset_enabled",
        "exact_reset_target",
        "max_resets_per_game",
    ] {
        assert_eq!(
            vis_of(key),
            Some(("end_mode", RuleValue::Enum("score_limit".into())))
        );
    }
    assert_eq!(
        vis_of("fixed_rounds"),
        Some(("end_mode", RuleValue::Enum("fixed_rounds".into())))
    );

    // Invalid configurations fail.
    let mut bad = CaboRules::default().to_map();
    bad.insert("target_score".into(), RuleValue::Int(103));
    assert!(game.validate_rules(&bad).is_err());

    let mut missing = BTreeMap::new();
    missing.insert("end_mode".into(), RuleValue::Enum("score_limit".into()));
    assert!(game.validate_rules(&missing).is_err());

    // Player count bounds.
    let rules = CaboRules::default().to_map();
    assert!(game.new_match(&make_players(1), &rules, 1).is_err());
    assert!(game.new_match(&make_players(5), &rules, 1).is_err());
    for count in 2..=4 {
        assert!(game.new_match(&make_players(count), &rules, 1).is_ok());
    }
}

#[test]
fn initial_peek_validation_and_anti_cheat_projection() {
    let game = CaboGame;
    let rules = CaboRules::default().to_map();
    let mut state = game.new_match(&make_players(3), &rules, 42).unwrap();

    // Cannot confirm ready before 2 peeks.
    assert!(matches!(
        game.apply_action(&mut state, &pid(0), CaboAction::ConfirmReady),
        Err(GameActionError::RuleViolation(_))
    ));
    // First peek succeeds and emits one-shot private reveal.
    let ev = game
        .apply_action(
            &mut state,
            &pid(0),
            CaboAction::InitialPeek { slot_index: 0 },
        )
        .unwrap();
    let reveal = ev[0].private_reveal.as_ref().unwrap();
    assert_eq!(reveal.recipient, pid(0));
    assert_eq!(reveal.cards[0].owner_id, Some(pid(0)));
    assert_eq!(reveal.cards[0].slot_index, Some(0));
    assert_eq!(reveal.cards[0].numeric_value, Some(state.hands[0][0].value));
    assert_eq!(reveal.reason, RevealReason::InitialPeek);

    // Projection MUST still strip the value even for p0!
    let view = game.project_for_player(&state, Some(&pid(0)));
    assert_eq!(view.players[0].cards[0].value, None);
    assert!(!view.players[0].cards[0].face_up);
    assert_eq!(view.viewer_peeks_remaining, 1);

    // Duplicate peek rejected.
    assert!(matches!(
        game.apply_action(
            &mut state,
            &pid(0),
            CaboAction::InitialPeek { slot_index: 0 }
        ),
        Err(GameActionError::InvalidTarget(_))
    ));
    // Second peek succeeds; 3rd rejected.
    game.apply_action(
        &mut state,
        &pid(0),
        CaboAction::InitialPeek { slot_index: 2 },
    )
    .unwrap();
    assert!(matches!(
        game.apply_action(
            &mut state,
            &pid(0),
            CaboAction::InitialPeek { slot_index: 3 }
        ),
        Err(GameActionError::RuleViolation(_))
    ));
    game.apply_action(&mut state, &pid(0), CaboAction::ConfirmReady)
        .unwrap();
    assert!(matches!(
        game.apply_action(&mut state, &pid(0), CaboAction::ConfirmReady),
        Err(GameActionError::RuleViolation(_))
    ));

    // Finish remaining players.
    for i in 1..3 {
        game.apply_action(
            &mut state,
            &pid(i),
            CaboAction::InitialPeek { slot_index: 0 },
        )
        .unwrap();
        game.apply_action(
            &mut state,
            &pid(i),
            CaboAction::InitialPeek { slot_index: 1 },
        )
        .unwrap();
        game.apply_action(&mut state, &pid(i), CaboAction::ConfirmReady)
            .unwrap();
    }
    assert_eq!(state.phase, CaboPhase::Playing);
    assert_eq!(state.active_player_idx, 0);
    assert_no_hidden_leaks(&game, &state);
}

#[test]
fn matching_and_mismatch_exchange_penalties_from_deck() {
    let game = CaboGame;
    let rules = CaboRules::default().to_map();
    let mut state = game.new_match(&make_players(2), &rules, 7).unwrap();
    complete_initial_peeks(&game, &mut state);

    // Setup matching pair in p0 hand at slots 1 and 3, known drawn card 2.
    state.hands[0] = vec![
        CardState {
            value: 4,
            face_up: false,
        },
        CardState {
            value: 9,
            face_up: false,
        },
        CardState {
            value: 5,
            face_up: false,
        },
        CardState {
            value: 9,
            face_up: false,
        },
    ];
    state.bot_memories.get_mut(&pid(0)).unwrap().known_own =
        BTreeMap::from([(0, 4), (1, 9), (2, 5), (3, 9)]);
    state.deck.push(2);
    // Keep card count balanced for this synthetic check: skip conservation assertion here.
    game.apply_action(&mut state, &pid(0), CaboAction::DrawDeck)
        .unwrap();
    assert_eq!(
        game.project_for_player(&state, Some(&pid(0))).drawn_card,
        Some(2)
    );
    assert_eq!(
        game.project_for_player(&state, Some(&pid(1))).drawn_card,
        None
    );
    assert_eq!(game.project_for_tv(&state).drawn_discard_card, None);
    assert!(game.project_for_tv(&state).active_has_drawn_card);

    game.apply_action(
        &mut state,
        &pid(0),
        CaboAction::ExchangeDrawn {
            slot_indices: vec![3, 1],
        },
    )
    .unwrap();
    // Hand shrunk to 3 cards: [4, 2 (face-down), 5].
    assert_eq!(state.hands[0].len(), 3);
    assert_eq!(state.hands[0][0].value, 4);
    assert_eq!(
        state.hands[0][1],
        CardState {
            value: 2,
            face_up: false
        }
    );
    assert_eq!(state.hands[0][2].value, 5);
    assert_eq!(
        state.bot_memories.get(&pid(0)).unwrap().known_own,
        BTreeMap::from([(0, 4), (1, 2), (2, 5)])
    );

    // Now test 2-card mismatch for p1.
    state.hands[1] = vec![
        CardState {
            value: 3,
            face_up: false,
        },
        CardState {
            value: 8,
            face_up: false,
        },
        CardState {
            value: 10,
            face_up: false,
        },
        CardState {
            value: 11,
            face_up: false,
        },
    ];
    state.deck.push(1);
    game.apply_action(&mut state, &pid(1), CaboAction::DrawDeck)
        .unwrap();
    let ev = game
        .apply_action(
            &mut state,
            &pid(1),
            CaboAction::ExchangeDrawn {
                slot_indices: vec![0, 2],
            },
        )
        .unwrap();
    assert!(ev.iter().any(|e| e.sfx == SfxCue::Penalty));
    assert_eq!(state.hands[1].len(), 5);
    assert!(state.hands[1][0].face_up && state.hands[1][0].value == 3);
    assert!(!state.hands[1][1].face_up);
    assert!(state.hands[1][2].face_up && state.hands[1][2].value == 10);
    assert!(!state.hands[1][3].face_up);
    assert_eq!(
        state.hands[1][4],
        CardState {
            value: 1,
            face_up: false
        }
    );

    // Now test 3-card mismatch for p0 (adds drawn card + 1 extra penalty card face-down).
    state.hands[0] = vec![
        CardState {
            value: 6,
            face_up: false,
        },
        CardState {
            value: 6,
            face_up: false,
        },
        CardState {
            value: 7,
            face_up: false,
        },
        CardState {
            value: 2,
            face_up: false,
        },
    ];
    state.deck.push(13); // extra penalty card (drawn second)
    state.deck.push(0); // drawn card
    game.apply_action(&mut state, &pid(0), CaboAction::DrawDeck)
        .unwrap();
    let ev3 = game
        .apply_action(
            &mut state,
            &pid(0),
            CaboAction::ExchangeDrawn {
                slot_indices: vec![0, 1, 2],
            },
        )
        .unwrap();
    assert!(ev3.iter().any(|e| e.sfx == SfxCue::Penalty));
    assert_eq!(state.hands[0].len(), 6);
    assert!(state.hands[0][0].face_up && state.hands[0][1].face_up && state.hands[0][2].face_up);
    assert_eq!(
        state.hands[0][4],
        CardState {
            value: 0,
            face_up: false
        }
    );
    assert_eq!(
        state.hands[0][5],
        CardState {
            value: 13,
            face_up: false
        }
    );
}

#[test]
fn discard_drawn_stays_face_up_and_shows_on_tv() {
    let game = CaboGame;
    let rules = CaboRules::default().to_map();
    let mut state = game.new_match(&make_players(2), &rules, 99).unwrap();
    complete_initial_peeks(&game, &mut state);

    state.discard.push(1);
    game.apply_action(&mut state, &pid(0), CaboAction::DrawDiscard)
        .unwrap();

    // TV shows discard-drawn card publicly.
    let tv = game.project_for_tv(&state);
    assert!(tv.active_has_drawn_card);
    assert!(tv.drawn_from_discard);
    assert_eq!(tv.drawn_discard_card, Some(1));

    // Cannot discard a card drawn from discard pile.
    assert!(matches!(
        game.apply_action(&mut state, &pid(0), CaboAction::DiscardDrawn),
        Err(GameActionError::InvalidPhase(_))
    ));

    // Valid single exchange keeps the card face-up.
    game.apply_action(
        &mut state,
        &pid(0),
        CaboAction::ExchangeDiscard {
            slot_indices: vec![2],
        },
    )
    .unwrap();
    assert_eq!(
        state.hands[0][2],
        CardState {
            value: 1,
            face_up: true
        }
    );
    let view_other = game.project_for_player(&state, Some(&pid(1)));
    assert_eq!(view_other.players[0].cards[2].value, Some(1));

    // Mismatch exchange from discard also appends the discard card face-up!
    state.hands[1][0].value = 3;
    state.hands[1][1].value = 4;
    state.discard.push(2);
    game.apply_action(&mut state, &pid(1), CaboAction::DrawDiscard)
        .unwrap();
    game.apply_action(
        &mut state,
        &pid(1),
        CaboAction::ExchangeDiscard {
            slot_indices: vec![0, 1],
        },
    )
    .unwrap();
    assert_eq!(state.hands[1].len(), 5);
    assert!(state.hands[1][0].face_up && state.hands[1][1].face_up);
    assert_eq!(
        state.hands[1][4],
        CardState {
            value: 2,
            face_up: true
        }
    );
}

#[test]
fn abilities_peek_spy_swap_and_skip() {
    let game = CaboGame;
    let rules = CaboRules::default().to_map();
    let mut state = game.new_match(&make_players(2), &rules, 13).unwrap();
    complete_initial_peeks(&game, &mut state);

    // 7 -> PeekOwn
    state.deck.push(7);
    game.apply_action(&mut state, &pid(0), CaboAction::DrawDeck)
        .unwrap();
    game.apply_action(&mut state, &pid(0), CaboAction::DiscardDrawn)
        .unwrap();
    assert_eq!(state.turn_stage, TurnStage::AbilityPeekOwn);
    let ev = game
        .apply_action(
            &mut state,
            &pid(0),
            CaboAction::UsePeekOwn { slot_index: 3 },
        )
        .unwrap();
    assert_eq!(
        ev[0]
            .private_reveal
            .as_ref()
            .map(|r| (r.recipient.clone(), r.reason)),
        Some((pid(0), RevealReason::PeekOwn))
    );
    assert!(!state.hands[0][3].face_up);

    // 9 -> SpyOther (cannot target self)
    state.deck.push(9);
    game.apply_action(&mut state, &pid(1), CaboAction::DrawDeck)
        .unwrap();
    game.apply_action(&mut state, &pid(1), CaboAction::DiscardDrawn)
        .unwrap();
    assert_eq!(state.turn_stage, TurnStage::AbilitySpyOther);
    assert!(matches!(
        game.apply_action(
            &mut state,
            &pid(1),
            CaboAction::UseSpyOther {
                target_player: pid(1),
                slot_index: 0
            }
        ),
        Err(GameActionError::InvalidTarget(_))
    ));
    let ev = game
        .apply_action(
            &mut state,
            &pid(1),
            CaboAction::UseSpyOther {
                target_player: pid(0),
                slot_index: 2,
            },
        )
        .unwrap();
    assert_eq!(
        ev[0].private_reveal.as_ref().map(|r| (
            &r.recipient,
            r.cards[0].owner_id.as_ref(),
            r.reason
        )),
        Some((&pid(1), Some(&pid(0)), RevealReason::SpyOther))
    );
    assert!(!state.hands[0][2].face_up);

    // 11 -> Swap preserves each card's face_up flag
    state.hands[0][0] = CardState {
        value: 12,
        face_up: true,
    };
    state.hands[1][1] = CardState {
        value: 0,
        face_up: false,
    };
    state.deck.push(11);
    game.apply_action(&mut state, &pid(0), CaboAction::DrawDeck)
        .unwrap();
    game.apply_action(&mut state, &pid(0), CaboAction::DiscardDrawn)
        .unwrap();
    assert_eq!(state.turn_stage, TurnStage::AbilitySwap);
    game.apply_action(
        &mut state,
        &pid(0),
        CaboAction::UseSwap {
            own_slot: 0,
            target_player: pid(1),
            target_slot: 1,
        },
    )
    .unwrap();
    assert_eq!(
        state.hands[0][0],
        CardState {
            value: 0,
            face_up: false
        }
    );
    assert_eq!(
        state.hands[1][1],
        CardState {
            value: 12,
            face_up: true
        }
    );

    // SkipAbility works.
    state.deck.push(12);
    game.apply_action(&mut state, &pid(1), CaboAction::DrawDeck)
        .unwrap();
    game.apply_action(&mut state, &pid(1), CaboAction::DiscardDrawn)
        .unwrap();
    game.apply_action(&mut state, &pid(1), CaboAction::SkipAbility)
        .unwrap();
    assert_eq!(state.active_player_idx, 0);
    assert_eq!(state.turn_stage, TurnStage::ChooseAction);
}

#[test]
fn cabo_tie_success_fail_penalty_and_next_starter() {
    let game = CaboGame;
    let rules = CaboRules::default().to_map();
    let mut state = game.new_match(&make_players(3), &rules, 5).unwrap();
    complete_initial_peeks(&game, &mut state);

    // Set p0 and p1 tied at 4, p2 at 10. p0 calls CABO and wins tie (0 points).
    for (i, vals) in [[1, 1, 1, 1], [2, 0, 1, 1], [3, 3, 2, 2]]
        .iter()
        .enumerate()
    {
        state.hands[i] = vals
            .iter()
            .map(|&v| CardState {
                value: v,
                face_up: false,
            })
            .collect();
    }

    let ev = game
        .apply_action(&mut state, &pid(0), CaboAction::CallCabo)
        .unwrap();
    assert!(ev.iter().any(|e| e.sfx == SfxCue::CaboCalled));
    assert!(matches!(
        game.apply_action(&mut state, &pid(1), CaboAction::CallCabo),
        Err(GameActionError::RuleViolation(_))
    ));

    // p1 and p2 draw & discard harmless 0s so sums stay unchanged.
    state.deck.push(0);
    state.deck.push(0);
    game.apply_action(&mut state, &pid(1), CaboAction::DrawDeck)
        .unwrap();
    game.apply_action(&mut state, &pid(1), CaboAction::DiscardDrawn)
        .unwrap();
    assert_eq!(state.phase, CaboPhase::Playing);
    game.apply_action(&mut state, &pid(2), CaboAction::DrawDeck)
        .unwrap();
    game.apply_action(&mut state, &pid(2), CaboAction::DiscardDrawn)
        .unwrap();

    assert_eq!(state.phase, CaboPhase::RoundEnd);
    let summary = state.last_round_summary.as_ref().unwrap();
    assert_eq!(summary.cabo_caller, Some(pid(0)));
    assert_eq!(summary.cabo_success, Some(true));
    assert_eq!(summary.player_results[0].round_delta, 0);
    assert_eq!(summary.player_results[1].round_delta, 4);
    assert_eq!(summary.player_results[2].round_delta, 10);

    // Next round starts with p0 (lowest last round score).
    game.start_next_round(&mut state, 123).unwrap();
    assert_eq!(state.round_number, 2);
    assert_eq!(state.start_player_idx, 0);
    assert_eq!(state.phase, CaboPhase::InitialPeek);
    assert!(state.bot_memories.values().all(|m| m.known_own.is_empty()));

    // Verify failed CABO adds penalty (+10) and clockwise tiebreak starter selection.
    complete_initial_peeks(&game, &mut state);
    state.hands[0] = [5, 5, 5, 5]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state.hands[1] = [1, 1, 1, 1]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state.hands[2] = [1, 1, 1, 1]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state.deck.push(0);
    state.deck.push(0);
    game.apply_action(&mut state, &pid(0), CaboAction::CallCabo)
        .unwrap();
    game.apply_action(&mut state, &pid(1), CaboAction::DrawDeck)
        .unwrap();
    game.apply_action(&mut state, &pid(1), CaboAction::DiscardDrawn)
        .unwrap();
    game.apply_action(&mut state, &pid(2), CaboAction::DrawDeck)
        .unwrap();
    game.apply_action(&mut state, &pid(2), CaboAction::DiscardDrawn)
        .unwrap();

    let summary2 = state.last_round_summary.as_ref().unwrap();
    assert_eq!(summary2.cabo_success, Some(false));
    assert_eq!(summary2.player_results[0].round_delta, 30); // 20 + 10
    assert_eq!(summary2.player_results[1].round_delta, 4);
    assert_eq!(summary2.player_results[2].round_delta, 4);

    // Tied at 4 between p1 and p2; previous starter was 0 -> clockwise closest is 1.
    game.start_next_round(&mut state, 456).unwrap();
    assert_eq!(state.start_player_idx, 1);
}

#[test]
fn kamikaze_overrides_cabo_and_respects_toggle() {
    let game = CaboGame;
    let mut rules = CaboRules::default();
    let mut state = game
        .new_match(&make_players(3), &rules.to_map(), 11)
        .unwrap();
    complete_initial_peeks(&game, &mut state);

    state.hands[0] = [0, 0, 1, 1]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state.hands[1] = [13, 12, 13, 12]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state.hands[2] = [2, 2, 2, 2]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state.deck.push(0);
    state.deck.push(0);

    game.apply_action(&mut state, &pid(0), CaboAction::CallCabo)
        .unwrap();
    game.apply_action(&mut state, &pid(1), CaboAction::DrawDeck)
        .unwrap();
    game.apply_action(&mut state, &pid(1), CaboAction::DiscardDrawn)
        .unwrap();
    game.apply_action(&mut state, &pid(2), CaboAction::DrawDeck)
        .unwrap();
    let ev = game
        .apply_action(&mut state, &pid(2), CaboAction::DiscardDrawn)
        .unwrap();
    assert!(ev.iter().any(|e| e.sfx == SfxCue::Kamikaze));

    let summary = state.last_round_summary.as_ref().unwrap();
    assert_eq!(summary.kamikaze_player, Some(pid(1)));
    assert_eq!(summary.cabo_success, None);
    assert_eq!(summary.player_results[0].round_delta, 50);
    assert_eq!(summary.player_results[1].round_delta, 0);
    assert_eq!(summary.player_results[2].round_delta, 50);

    // Disabled kamikaze scores normally.
    rules.kamikaze_enabled = false;
    let mut state_off = game
        .new_match(&make_players(2), &rules.to_map(), 11)
        .unwrap();
    complete_initial_peeks(&game, &mut state_off);
    state_off.hands[0] = [12, 12, 13, 13]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state_off.hands[1] = [1, 1, 1, 1]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state_off.deck.push(0);
    game.apply_action(&mut state_off, &pid(0), CaboAction::CallCabo)
        .unwrap();
    game.apply_action(&mut state_off, &pid(1), CaboAction::DrawDeck)
        .unwrap();
    game.apply_action(&mut state_off, &pid(1), CaboAction::DiscardDrawn)
        .unwrap();
    let summary_off = state_off.last_round_summary.as_ref().unwrap();
    assert_eq!(summary_off.kamikaze_player, None);
    assert_eq!(summary_off.player_results[0].round_delta, 60); // 50 + 10 fail penalty
}

#[test]
fn exact_reset_respects_max_resets_and_strict_target_end() {
    let game = CaboGame;
    let rules = CaboRules {
        end_mode: CaboEndMode::ScoreLimit,
        target_score: 100,
        exact_reset_enabled: true,
        exact_reset_target: 50,
        max_resets_per_game: 1,
        kamikaze_enabled: false,
        ..CaboRules::default()
    };
    let mut state = game
        .new_match(&make_players(2), &rules.to_map(), 21)
        .unwrap();

    // Hit 100 once -> resets to 50, game continues.
    state.total_scores = vec![50, 0];
    complete_initial_peeks(&game, &mut state);
    state.hands[0] = [12, 12, 13, 13]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state.hands[1] = [0, 0, 0, 0]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state.deck.clear(); // forces deck depletion end on turn finish
    state.deck.push(0);
    game.apply_action(&mut state, &pid(0), CaboAction::DrawDeck)
        .unwrap();
    game.apply_action(&mut state, &pid(0), CaboAction::DiscardDrawn)
        .unwrap();
    assert_eq!(state.phase, CaboPhase::RoundEnd);
    assert_eq!(state.total_scores[0], 50);
    assert_eq!(state.resets_used[0], 1);
    assert!(state.last_round_summary.as_ref().unwrap().deck_depleted);
    assert!(state.last_round_summary.as_ref().unwrap().player_results[0].reset_triggered);

    // Hit 100 a second time -> max_resets_per_game=1 exhausted -> stays at 100, still NOT game over!
    game.start_next_round(&mut state, 22).unwrap();
    complete_initial_peeks(&game, &mut state);
    state.active_player_idx = 0;
    state.hands[0] = [12, 12, 13, 13]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state.hands[1] = [0, 0, 0, 0]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state.deck.clear();
    state.deck.push(0);
    game.apply_action(&mut state, &pid(0), CaboAction::DrawDeck)
        .unwrap();
    game.apply_action(&mut state, &pid(0), CaboAction::DiscardDrawn)
        .unwrap();
    assert_eq!(state.phase, CaboPhase::RoundEnd);
    assert_eq!(state.total_scores[0], 100);
    assert!(!state.last_round_summary.as_ref().unwrap().player_results[0].reset_triggered);

    // Score 1 more -> 101 > 100 -> GameOver!
    game.start_next_round(&mut state, 23).unwrap();
    complete_initial_peeks(&game, &mut state);
    state.active_player_idx = 0;
    state.hands[0] = [1, 0, 0, 0]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state.hands[1] = [0, 0, 0, 0]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state.deck.clear();
    state.deck.push(0);
    game.apply_action(&mut state, &pid(0), CaboAction::DrawDeck)
        .unwrap();
    game.apply_action(&mut state, &pid(0), CaboAction::DiscardDrawn)
        .unwrap();
    assert_eq!(state.phase, CaboPhase::GameOver);
    assert!(game.is_match_over(&state));
    assert_eq!(state.winner_ids, vec![pid(1)]);
}

#[test]
fn fixed_rounds_and_high_stakes_double_reset() {
    let game = CaboGame;
    let presets = built_in_presets();
    let high_stakes = presets.iter().find(|p| p.id == "high-stakes").unwrap();
    let mut state = game
        .new_match(&make_players(2), &high_stakes.values, 33)
        .unwrap();

    for expected_resets in 1..=2u8 {
        state.total_scores[0] = 100;
        complete_initial_peeks(&game, &mut state);
        state.active_player_idx = 0;
        state.hands[0] = [12, 12, 13, 13]
            .into_iter()
            .map(|v| CardState {
                value: v,
                face_up: false,
            })
            .collect();
        state.hands[1] = [0, 0, 0, 0]
            .into_iter()
            .map(|v| CardState {
                value: v,
                face_up: false,
            })
            .collect();
        state.rules.kamikaze_enabled = false;
        state.deck.clear();
        state.deck.push(0);
        game.apply_action(&mut state, &pid(0), CaboAction::DrawDeck)
            .unwrap();
        game.apply_action(&mut state, &pid(0), CaboAction::DiscardDrawn)
            .unwrap();
        assert_eq!(state.total_scores[0], 75);
        assert_eq!(state.resets_used[0], expected_resets);
        game.start_next_round(&mut state, 33 + expected_resets as u64)
            .unwrap();
    }

    // 3rd hit stays at 150 (no reset left).
    state.total_scores[0] = 100;
    complete_initial_peeks(&game, &mut state);
    state.active_player_idx = 0;
    state.hands[0] = [12, 12, 13, 13]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state.hands[1] = [0, 0, 0, 0]
        .into_iter()
        .map(|v| CardState {
            value: v,
            face_up: false,
        })
        .collect();
    state.deck.clear();
    state.deck.push(0);
    game.apply_action(&mut state, &pid(0), CaboAction::DrawDeck)
        .unwrap();
    game.apply_action(&mut state, &pid(0), CaboAction::DiscardDrawn)
        .unwrap();
    assert_eq!(state.total_scores[0], 150);
    assert_eq!(state.resets_used[0], 2);

    // Fixed rounds ends cleanly on round 3.
    let blitz = presets
        .iter()
        .find(|p| p.id == "three-round-blitz")
        .unwrap();
    let mut bstate = game.new_match(&make_players(2), &blitz.values, 44).unwrap();
    for round in 1..=3 {
        complete_initial_peeks(&game, &mut bstate);
        bstate.hands[0] = [1, 1, 1, 1]
            .into_iter()
            .map(|v| CardState {
                value: v,
                face_up: false,
            })
            .collect();
        bstate.hands[1] = [2, 2, 2, 2]
            .into_iter()
            .map(|v| CardState {
                value: v,
                face_up: false,
            })
            .collect();
        bstate.deck.clear();
        bstate.deck.push(0);
        let active_id = bstate.players[bstate.active_player_idx].id.clone();
        game.apply_action(&mut bstate, &active_id, CaboAction::DrawDeck)
            .unwrap();
        game.apply_action(&mut bstate, &active_id, CaboAction::DiscardDrawn)
            .unwrap();
        if round < 3 {
            assert_eq!(bstate.phase, CaboPhase::RoundEnd);
            game.start_next_round(&mut bstate, 44 + round).unwrap();
        } else {
            assert_eq!(bstate.phase, CaboPhase::GameOver);
            assert_eq!(bstate.winner_ids, vec![pid(0)]);
        }
    }
}

#[test]
fn deterministic_replay_matches_identically() {
    let game = CaboGame;
    let rules = CaboRules::default().to_map();
    let run = |seed| {
        let mut state = game.new_match(&make_players(3), &rules, seed).unwrap();
        let mut step = 0u64;
        while state.phase != CaboPhase::GameOver {
            match state.phase {
                CaboPhase::InitialPeek => {
                    let seat = (0..3)
                        .find(|&i| !state.initial_ready[i])
                        .expect("at least one seat unready");
                    let id = state.players[seat].id.clone();
                    let action = game.bot_decide(&mut state, &id, seed ^ step).unwrap();
                    game.apply_action(&mut state, &id, action).unwrap();
                }
                CaboPhase::Playing => {
                    let id = state.players[state.active_player_idx].id.clone();
                    let action = game.bot_decide(&mut state, &id, seed ^ step).unwrap();
                    game.apply_action(&mut state, &id, action).unwrap();
                }
                CaboPhase::RoundEnd => {
                    let next_seed = seed.wrapping_add(state.round_number as u64 * 97);
                    game.start_next_round(&mut state, next_seed).unwrap();
                }
                CaboPhase::GameOver => break,
            }
            step += 1;
        }
        (state.round_number, state.total_scores, state.winner_ids)
    };

    assert_eq!(run(0xCAFE_BABE), run(0xCAFE_BABE));
}

#[test]
fn fuzz_500_bot_games_all_presets_and_player_counts() {
    let game = CaboGame;
    let presets = built_in_presets();

    let mut total_rounds = 0usize;
    let mut total_actions = 0usize;
    let mut total_kamikaze = 0usize;
    let mut total_resets = 0usize;
    let mut total_deck_depletions = 0usize;
    let mut total_cabo_calls = 0usize;
    let mut total_cabo_wins = 0usize;
    let mut total_cabo_fails = 0usize;
    let mut max_rounds_in_game = 0u16;
    let mut max_steps_in_game = 0usize;

    for game_idx in 0..500usize {
        let preset = &presets[game_idx % presets.len()];
        let player_count = 2 + (game_idx % 3); // 2, 3, 4
        let seed = 10_000 + game_idx as u64 * 7919;

        let mut state = game
            .new_match(&make_players(player_count), &preset.values, seed)
            .expect("new_match");
        assert_card_conservation(&state);
        assert_no_hidden_leaks(&game, &state);

        let mut game_steps = 0usize;
        while state.phase != CaboPhase::GameOver {
            game_steps += 1;
            assert!(
                game_steps < 10_000,
                "potential deadlock in game {game_idx} (preset={}, players={player_count}, round={}, phase={:?}, stage={:?}, deck={}, discard_top={:?}, scores={:?}, hands={:?})",
                preset.id,
                state.round_number,
                state.phase,
                state.turn_stage,
                state.deck.len(),
                state.discard.last(),
                state.total_scores,
                state.hands
            );

            match state.phase {
                CaboPhase::InitialPeek => {
                    let seat = (0..player_count)
                        .find(|&i| !state.initial_ready[i])
                        .expect("unready seat");
                    let id = state.players[seat].id.clone();
                    let action = game
                        .bot_decide(&mut state, &id, seed ^ (game_steps as u64))
                        .expect("bot initial peek action");
                    // Round-trip serde check on sample actions.
                    if game_steps <= 5 {
                        let json = serde_json::to_string(&action).unwrap();
                        let decoded: CaboAction = serde_json::from_str(&json).unwrap();
                        assert_eq!(decoded, action);
                    }
                    game.apply_action(&mut state, &id, action)
                        .expect("initial peek action valid");
                    total_actions += 1;
                }
                CaboPhase::Playing => {
                    let id = state.players[state.active_player_idx].id.clone();
                    let action = game
                        .bot_decide(&mut state, &id, seed ^ (game_steps as u64))
                        .expect("bot playing action");
                    game.apply_action(&mut state, &id, action)
                        .expect("bot playing action must be legal");
                    total_actions += 1;

                    if state.phase == CaboPhase::RoundEnd || state.phase == CaboPhase::GameOver {
                        total_rounds += 1;
                        if let Some(summary) = &state.last_round_summary {
                            if summary.kamikaze_player.is_some() {
                                total_kamikaze += 1;
                            }
                            if summary.deck_depleted {
                                total_deck_depletions += 1;
                            }
                            if summary.cabo_caller.is_some() {
                                total_cabo_calls += 1;
                            }
                            match summary.cabo_success {
                                Some(true) => total_cabo_wins += 1,
                                Some(false) => total_cabo_fails += 1,
                                None => {}
                            }
                            total_resets += summary
                                .player_results
                                .iter()
                                .filter(|r| r.reset_triggered)
                                .count();
                        }
                    }
                }
                CaboPhase::RoundEnd => {
                    let next_seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(state.round_number as u64);
                    game.start_next_round(&mut state, next_seed)
                        .expect("start_next_round");
                }
                CaboPhase::GameOver => break,
            }

            assert_card_conservation(&state);
            assert_no_hidden_leaks(&game, &state);
        }

        // Verify JSON serialization of both views on final game state.
        let p_view_json =
            serde_json::to_string(&game.project_for_player(&state, Some(&pid(0)))).unwrap();
        let _: CaboPlayerView = serde_json::from_str(&p_view_json).unwrap();
        let tv_view_json = serde_json::to_string(&game.project_for_tv(&state)).unwrap();
        let _: CaboTvView = serde_json::from_str(&tv_view_json).unwrap();

        assert!(game.is_match_over(&state));
        assert!(!state.winner_ids.is_empty());
        max_rounds_in_game = max_rounds_in_game.max(state.round_number);
        max_steps_in_game = max_steps_in_game.max(game_steps);
    }

    println!(
        "FUZZ_METRICS games=500 rounds={total_rounds} actions={total_actions} cabo_calls={total_cabo_calls} cabo_wins={total_cabo_wins} cabo_fails={total_cabo_fails} kamikaze={total_kamikaze} resets={total_resets} deck_depletions={total_deck_depletions} max_rounds={max_rounds_in_game} max_steps={max_steps_in_game}"
    );
}
