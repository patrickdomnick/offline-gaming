use game_exploding_kittens::{
    EkAction, EkCardKind, EkPhase, EkPlayerView, EkRules, EkState, EkTvView, ExplodingKittensGame,
    GAME_ID, build_deck_parts, built_in_presets, is_party_pack,
};
use platform_core::{
    AvatarId, GameActionError, GameModule, PlayerId, PlayerInfo, PlayerRole, RevealReason,
    RuleValue, SeatCardLayout, SfxCue,
};
use std::collections::{BTreeMap, BTreeSet};

fn pid(i: usize) -> PlayerId {
    PlayerId(format!("p{i}"))
}

fn make_players(count: usize) -> Vec<PlayerInfo> {
    (0..count)
        .map(|i| PlayerInfo {
            id: pid(i),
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

fn total_expected_cards(player_count: usize) -> usize {
    let (pool, defuses, kittens) = build_deck_parts(player_count);
    pool.len() + defuses + kittens
}

fn assert_conservation(state: &EkState) {
    let count = state.players.len();
    let hand_total: usize = state.hands.iter().map(Vec::len).sum();
    let total =
        state.deck.len() + state.discard.len() + hand_total + usize::from(state.pending_kitten);
    assert_eq!(
        total,
        total_expected_cards(count),
        "card conservation broken: deck={}, discard={}, hands={hand_total}, pending_kitten={}",
        state.deck.len(),
        state.discard.len(),
        state.pending_kitten
    );

    // Alive players - 1 == kittens in deck + pending_kitten
    let alive = state.alive.iter().filter(|&&a| a).count();
    let kittens_in_deck = state
        .deck
        .iter()
        .filter(|&&c| c == EkCardKind::ExplodingKitten)
        .count();
    let expected_kittens = alive.saturating_sub(1);
    assert_eq!(
        kittens_in_deck + usize::from(state.pending_kitten),
        expected_kittens,
        "kitten invariant broken: alive={alive}, in_deck={kittens_in_deck}, pending={}",
        state.pending_kitten
    );

    // No alive or dead player ever holds an Exploding Kitten in hand.
    for (i, hand) in state.hands.iter().enumerate() {
        assert!(
            !hand.contains(&EkCardKind::ExplodingKitten),
            "player {i} must never hold an Exploding Kitten in hand"
        );
    }

    // No eliminated player is ever in awaiting_nope_players.
    for id in &state.awaiting_nope_players {
        let idx = state.players.iter().position(|p| &p.id == id).unwrap();
        assert!(
            state.alive[idx],
            "eliminated player in awaiting_nope_players"
        );
        assert!(
            state.hands[idx].contains(&EkCardKind::Nope),
            "player without Nope in awaiting_nope_players"
        );
    }
}

fn assert_privacy(game: &ExplodingKittensGame, state: &EkState) {
    let spec_view = game.project_for_player(state, None);
    assert!(spec_view.your_hand.is_empty());
    assert!(!spec_view.can_nope);
    assert!(!spec_view.can_pass_nope);
    assert_eq!(spec_view.deck_count, state.deck.len());

    let tv_view = game.project_for_tv(state);
    assert_eq!(tv_view.deck_count, state.deck.len());
    let tv_json = serde_json::to_string(&tv_view).unwrap();
    assert!(!tv_json.contains("your_hand"));
    assert!(!tv_json.contains("\"deck\""));

    for (i, p) in state.players.iter().enumerate() {
        let view = game.project_for_player(state, Some(&p.id));
        assert_eq!(view.your_hand.len(), state.hands[i].len());
        let mut expected = state.hands[i].clone();
        expected.sort_by_key(|c| c.sort_order());
        assert_eq!(view.your_hand, expected);
        assert_eq!(view.players.len(), state.players.len());
        for (j, seat) in view.players.iter().enumerate() {
            assert_eq!(seat.hand_count, state.hands[j].len());
        }
        // View JSON must never include full deck array or defuse insertion index keys.
        let p_json = serde_json::to_string(&view).unwrap();
        assert!(!p_json.contains("\"deck\":"));
        assert!(!p_json.contains("position"));
    }

    let scene = game.project_table_scene(state);
    assert_eq!(scene.seats.len(), state.players.len());
    for (i, seat) in scene.seats.iter().enumerate() {
        assert_eq!(seat.layout, SeatCardLayout::Fan);
        if state.alive[i] {
            assert_eq!(seat.cards.len(), state.hands[i].len().min(10));
            assert!(seat.cards.iter().all(|c| !c.face_up));
        } else {
            assert!(seat.cards.is_empty());
            assert_eq!(seat.status_badge.as_deref(), Some("ELIMINATED"));
        }
    }
}

fn fresh_custom_state(
    player_count: usize,
    hands: Vec<Vec<EkCardKind>>,
    deck: Vec<EkCardKind>,
    discard: Vec<EkCardKind>,
    rules: EkRules,
) -> EkState {
    let game = ExplodingKittensGame;
    let mut state = game
        .new_match(&make_players(player_count), &rules.to_map(), 42)
        .unwrap();
    state.hands = hands;
    state.deck = deck;
    state.discard = discard;
    state.alive = vec![true; player_count];
    state.elimination_order.clear();
    state.active_player_idx = 0;
    state.turns_owed = 1;
    state.pending_kitten = false;
    state.pending_action = None;
    state.awaiting_nope_players.clear();
    state.phase = EkPhase::PlayerTurn;
    state
}

#[test]
fn descriptor_metadata_and_14_card_keys() {
    let game = ExplodingKittensGame;
    let desc = game.descriptor();
    assert_eq!(desc.id, GAME_ID);
    assert_eq!(desc.id, "exploding-kittens");
    assert_eq!(desc.min_players, 2);
    assert_eq!(desc.max_players, 8);
    assert_eq!(desc.card_keys.len(), 14);

    let keys: BTreeSet<&str> = desc.card_keys.iter().map(|k| k.key.as_str()).collect();
    let expected: BTreeSet<&str> = [
        "back",
        "exploding_kitten",
        "defuse",
        "nope",
        "attack",
        "skip",
        "favor",
        "shuffle",
        "see_future",
        "cat_taco",
        "cat_melon",
        "cat_potato",
        "cat_beard",
        "cat_rainbow",
    ]
    .into_iter()
    .collect();
    assert_eq!(keys, expected);

    assert!(game.validate_rules(&desc.default_rules).is_ok());
    let presets = built_in_presets();
    let preset_ids: Vec<&str> = presets.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(preset_ids, vec!["official-ek", "quick-fuse", "party-chaos"]);
    for preset in presets {
        assert!(game.validate_rules(&preset.values).is_ok());
    }
}

#[test]
fn deck_scaling_base_56_and_party_pack() {
    let game = ExplodingKittensGame;
    let rules = EkRules::default().to_map();

    for n in 2..=5 {
        assert!(!is_party_pack(n));
        let (pool, defuses, kittens) = build_deck_parts(n);
        assert_eq!(pool.len(), 46);
        assert_eq!(defuses, 6);
        assert_eq!(kittens, n - 1);
        // Official 56-card Base box contains 46 + 6 + 4 = 56 cards.
        assert_eq!(pool.len() + defuses + 4, 56);
        assert_eq!(pool.iter().filter(|&&c| c == EkCardKind::Attack).count(), 4);
        assert_eq!(pool.iter().filter(|&&c| c == EkCardKind::Skip).count(), 4);
        assert_eq!(pool.iter().filter(|&&c| c == EkCardKind::Favor).count(), 4);
        assert_eq!(
            pool.iter().filter(|&&c| c == EkCardKind::Shuffle).count(),
            4
        );
        assert_eq!(
            pool.iter().filter(|&&c| c == EkCardKind::SeeFuture).count(),
            5
        );
        assert_eq!(pool.iter().filter(|&&c| c == EkCardKind::Nope).count(), 5);
        assert_eq!(pool.iter().filter(|c| c.is_cat()).count(), 20);

        let state = game
            .new_match(&make_players(n), &rules, 100 + n as u64)
            .unwrap();
        assert!(!state.party_pack_active);
        assert_eq!(
            state.hands.iter().map(Vec::len).collect::<Vec<_>>(),
            vec![8; n]
        );
        assert!(state.hands.iter().all(|h| h.contains(&EkCardKind::Defuse)));
        assert_conservation(&state);
    }

    for n in 6..=8 {
        assert!(is_party_pack(n));
        let (pool, defuses, kittens) = build_deck_parts(n);
        assert_eq!(pool.len(), 92);
        assert_eq!(defuses, n + 2);
        assert_eq!(kittens, n - 1);

        let state = game
            .new_match(&make_players(n), &rules, 200 + n as u64)
            .unwrap();
        assert!(state.party_pack_active);
        assert_eq!(
            state.hands.iter().map(Vec::len).collect::<Vec<_>>(),
            vec![8; n]
        );
        assert!(state.hands.iter().all(|h| h.contains(&EkCardKind::Defuse)));
        assert_eq!(state.deck.len(), (92 - 7 * n) + 2 + (n - 1));
        assert_conservation(&state);
    }
}

#[test]
fn rejects_invalid_player_counts_and_rules() {
    let game = ExplodingKittensGame;
    let default_rules = EkRules::default().to_map();
    assert!(game.new_match(&make_players(1), &default_rules, 1).is_err());
    assert!(game.new_match(&make_players(9), &default_rules, 1).is_err());

    let mut bad = default_rules.clone();
    bad.insert("starting_hand_size".into(), RuleValue::Int(4));
    assert!(game.validate_rules(&bad).is_err());

    bad = default_rules.clone();
    bad.insert("starting_hand_size".into(), RuleValue::Int(9));
    assert!(game.validate_rules(&bad).is_err());

    bad = default_rules;
    bad.insert("rounds_to_win".into(), RuleValue::Int(0));
    assert!(game.validate_rules(&bad).is_err());
}

#[test]
fn defuse_secret_reinsertion_and_no_position_leak() {
    let game = ExplodingKittensGame;
    let mut state = fresh_custom_state(
        3,
        vec![
            vec![EkCardKind::Defuse, EkCardKind::Nope],
            vec![EkCardKind::Nope],
            vec![EkCardKind::CatTaco],
        ],
        vec![
            EkCardKind::ExplodingKitten,
            EkCardKind::CatMelon,
            EkCardKind::CatPotato,
            EkCardKind::ExplodingKitten,
        ],
        vec![],
        EkRules::default(),
    );

    let events = game
        .apply_action(&mut state, &pid(0), EkAction::DrawCard)
        .unwrap();
    assert_eq!(events[0].sfx, SfxCue::Defuse);
    assert_eq!(state.phase, EkPhase::DefuseInsert { player: pid(0) });
    assert!(state.pending_kitten);
    assert_eq!(state.round_defuses[0], 1);
    assert_eq!(state.exploding_kittens_in_deck(), 1);
    assert!(state.discard.contains(&EkCardKind::Defuse));

    // DefuseInsert cannot be Noped and cannot be answered by another player.
    assert!(matches!(
        game.apply_action(&mut state, &pid(0), EkAction::PlayNope),
        Err(GameActionError::InvalidPhase(_))
    ));
    assert!(matches!(
        game.apply_action(&mut state, &pid(1), EkAction::PlayNope),
        Err(GameActionError::NotYourTurn)
    ));
    assert!(matches!(
        game.apply_action(&mut state, &pid(1), EkAction::InsertKitten { position: 0 }),
        Err(GameActionError::NotYourTurn)
    ));
    // Out-of-bounds position rejected.
    assert!(matches!(
        game.apply_action(&mut state, &pid(0), EkAction::InsertKitten { position: 99 }),
        Err(GameActionError::InvalidTarget(_))
    ));

    let scene_during = game.project_table_scene(&state);
    assert_eq!(
        scene_during.seats[0].status_badge.as_deref(),
        Some("DEFUSED")
    );
    assert_eq!(scene_during.center_cards.len(), 2);

    // Insert secretly at index 2 (just above the bottom kitten).
    let insert_events = game
        .apply_action(&mut state, &pid(0), EkAction::InsertKitten { position: 2 })
        .unwrap();
    assert!(!state.pending_kitten);
    assert_eq!(state.phase, EkPhase::PlayerTurn);
    assert_eq!(state.active_player_idx, 1);
    assert_eq!(state.deck[2], EkCardKind::ExplodingKitten);
    assert_eq!(state.deck.len(), 4);
    assert!(!insert_events[0].summary.contains('2'));
    assert!(!insert_events[0].summary.contains("position"));
    assert_privacy(&game, &state);
    assert_eq!(state.deck[0], EkCardKind::CatMelon);
    assert_eq!(state.deck[1], EkCardKind::CatPotato);

    // Test position 0 (top) and bottom (deck.len()) as well.
    let mut state2 = fresh_custom_state(
        2,
        vec![vec![EkCardKind::Defuse], vec![EkCardKind::Defuse]],
        vec![
            EkCardKind::ExplodingKitten,
            EkCardKind::Skip,
            EkCardKind::Favor,
        ],
        vec![],
        EkRules::default(),
    );
    game.apply_action(&mut state2, &pid(0), EkAction::DrawCard)
        .unwrap();
    game.apply_action(&mut state2, &pid(0), EkAction::InsertKitten { position: 0 })
        .unwrap();
    assert_eq!(state2.deck[0], EkCardKind::ExplodingKitten);
    game.apply_action(&mut state2, &pid(1), EkAction::DrawCard)
        .unwrap();
    let bottom = state2.deck.len();
    game.apply_action(
        &mut state2,
        &pid(1),
        EkAction::InsertKitten { position: bottom },
    )
    .unwrap();
    assert_eq!(state2.deck.last(), Some(&EkCardKind::ExplodingKitten));
}

#[test]
fn exploding_kitten_eliminates_and_multi_round_progression() {
    let game = ExplodingKittensGame;
    let rules = EkRules {
        rounds_to_win: 2,
        ..EkRules::default()
    };
    let mut state = fresh_custom_state(
        2,
        vec![vec![EkCardKind::CatTaco], vec![EkCardKind::Defuse]],
        vec![EkCardKind::ExplodingKitten, EkCardKind::Skip],
        vec![],
        rules,
    );

    let events = game
        .apply_action(&mut state, &pid(0), EkAction::DrawCard)
        .unwrap();
    assert_eq!(events[0].sfx, SfxCue::Explosion);
    assert!(!state.alive[0]);
    assert!(state.alive[1]);
    assert_eq!(state.phase, EkPhase::RoundEnd);
    assert_eq!(state.round_winner_id, Some(pid(1)));
    assert_eq!(state.rounds_won, vec![0, 1]);
    assert_eq!(state.discard.last(), Some(&EkCardKind::ExplodingKitten));

    // Eliminated player cannot act.
    assert!(
        game.apply_action(&mut state, &pid(0), EkAction::DrawCard)
            .is_err()
    );

    let scene = game.project_table_scene(&state);
    assert_eq!(scene.seats[0].status_badge.as_deref(), Some("ELIMINATED"));
    assert!(scene.show_podium);
    assert!(scene.can_next_round);
    assert!(!scene.match_over);

    // Next round resets cleanly.
    game.start_next_round(&mut state, 999).unwrap();
    assert_eq!(state.round_number, 2);
    assert_eq!(state.phase, EkPhase::PlayerTurn);
    assert!(state.alive.iter().all(|&a| a));
    assert_eq!(state.active_player_idx, 1);
    assert_conservation(&state);

    // Force round 2 win for p1 -> GameOver.
    state.hands[0] = vec![EkCardKind::CatTaco];
    state.active_player_idx = 0;
    state.deck = vec![EkCardKind::ExplodingKitten];
    let events = game
        .apply_action(&mut state, &pid(0), EkAction::DrawCard)
        .unwrap();
    assert!(events.iter().any(|e| e.sfx == SfxCue::Victory));
    assert_eq!(state.phase, EkPhase::GameOver);
    assert!(game.is_match_over(&state));
    assert_eq!(state.winner_ids, vec![pid(1)]);
}

#[test]
fn attack_stacking_and_skip_vs_attack() {
    let game = ExplodingKittensGame;
    let mut stacking = fresh_custom_state(
        3,
        vec![
            vec![EkCardKind::Attack],
            vec![EkCardKind::Attack],
            vec![EkCardKind::Skip, EkCardKind::CatTaco],
        ],
        vec![
            EkCardKind::CatMelon,
            EkCardKind::CatPotato,
            EkCardKind::ExplodingKitten,
            EkCardKind::ExplodingKitten,
        ],
        vec![],
        EkRules {
            attack_stacking: true,
            ..EkRules::default()
        },
    );

    // p0 attacks p1 -> p1 owes 2.
    game.apply_action(
        &mut stacking,
        &pid(0),
        EkAction::PlayCard {
            card: EkCardKind::Attack,
        },
    )
    .unwrap();
    assert_eq!(stacking.active_player_idx, 1);
    assert_eq!(stacking.turns_owed, 2);

    // p1 stacks Attack -> p2 owes 4!
    game.apply_action(
        &mut stacking,
        &pid(1),
        EkAction::PlayCard {
            card: EkCardKind::Attack,
        },
    )
    .unwrap();
    assert_eq!(stacking.active_player_idx, 2);
    assert_eq!(stacking.turns_owed, 4);

    // p2 plays Skip -> cancels only 1 turn owed (4 -> 3), stays on p2!
    game.apply_action(
        &mut stacking,
        &pid(2),
        EkAction::PlayCard {
            card: EkCardKind::Skip,
        },
    )
    .unwrap();
    assert_eq!(stacking.active_player_idx, 2);
    assert_eq!(stacking.turns_owed, 3);

    // p2 draws a safe card -> cancels 1 turn owed (3 -> 2), stays on p2!
    game.apply_action(&mut stacking, &pid(2), EkAction::DrawCard)
        .unwrap();
    assert_eq!(stacking.active_player_idx, 2);
    assert_eq!(stacking.turns_owed, 2);

    // Now test attack_stacking: false -> 2 resets to 2 instead of stacking to 4.
    let mut no_stack = fresh_custom_state(
        3,
        vec![
            vec![EkCardKind::Attack],
            vec![EkCardKind::Attack],
            vec![EkCardKind::CatTaco],
        ],
        vec![
            EkCardKind::CatMelon,
            EkCardKind::ExplodingKitten,
            EkCardKind::ExplodingKitten,
        ],
        vec![],
        EkRules {
            attack_stacking: false,
            ..EkRules::default()
        },
    );
    game.apply_action(
        &mut no_stack,
        &pid(0),
        EkAction::PlayCard {
            card: EkCardKind::Attack,
        },
    )
    .unwrap();
    assert_eq!(no_stack.turns_owed, 2);
    game.apply_action(
        &mut no_stack,
        &pid(1),
        EkAction::PlayCard {
            card: EkCardKind::Attack,
        },
    )
    .unwrap();
    assert_eq!(no_stack.active_player_idx, 2);
    assert_eq!(no_stack.turns_owed, 2);
}

#[test]
fn favor_transfers_chosen_card_privately() {
    let game = ExplodingKittensGame;
    let mut state = fresh_custom_state(
        2,
        vec![
            vec![EkCardKind::Favor],
            vec![EkCardKind::CatTaco, EkCardKind::Defuse],
        ],
        vec![EkCardKind::ExplodingKitten, EkCardKind::Skip],
        vec![],
        EkRules::default(),
    );

    game.apply_action(
        &mut state,
        &pid(0),
        EkAction::PlayFavor {
            target_player: pid(1),
        },
    )
    .unwrap();
    assert_eq!(
        state.phase,
        EkPhase::FavorGiveCard {
            target_player: pid(1),
            requester: pid(0),
        }
    );

    // Wrong player or unheld card rejected.
    assert!(matches!(
        game.apply_action(
            &mut state,
            &pid(0),
            EkAction::GiveFavorCard {
                card: EkCardKind::CatTaco
            }
        ),
        Err(GameActionError::NotYourTurn)
    ));
    assert!(matches!(
        game.apply_action(
            &mut state,
            &pid(1),
            EkAction::GiveFavorCard {
                card: EkCardKind::Attack
            }
        ),
        Err(GameActionError::RuleViolation(_))
    ));

    let events = game
        .apply_action(
            &mut state,
            &pid(1),
            EkAction::GiveFavorCard {
                card: EkCardKind::CatTaco,
            },
        )
        .unwrap();
    assert_eq!(state.phase, EkPhase::PlayerTurn);
    assert_eq!(state.hands[0], vec![EkCardKind::CatTaco]);
    assert_eq!(state.hands[1], vec![EkCardKind::Defuse]);
    assert!(!events[0].summary.contains("Tacocat"));
    let reveal = events[0]
        .private_reveal
        .as_ref()
        .expect("private reveal to requester");
    assert_eq!(reveal.recipient, pid(0));
    assert_eq!(reveal.cards[0].card_key, "cat_taco");
}

#[test]
fn shuffle_and_see_the_future_emit_top_3_private_reveal() {
    let game = ExplodingKittensGame;
    let mut state = fresh_custom_state(
        2,
        vec![
            vec![EkCardKind::SeeFuture, EkCardKind::Shuffle, EkCardKind::Skip],
            vec![EkCardKind::Defuse],
        ],
        vec![
            EkCardKind::ExplodingKitten,
            EkCardKind::Attack,
            EkCardKind::Favor,
            EkCardKind::CatTaco,
        ],
        vec![],
        EkRules::default(),
    );

    let events = game
        .apply_action(
            &mut state,
            &pid(0),
            EkAction::PlayCard {
                card: EkCardKind::SeeFuture,
            },
        )
        .unwrap();
    let reveal = events
        .iter()
        .find_map(|e| e.private_reveal.as_ref())
        .expect("SeeFuture must emit PrivateRevealEvent");
    assert_eq!(reveal.recipient, pid(0));
    assert_eq!(reveal.reason, RevealReason::SeeFuture);
    assert_eq!(reveal.cards.len(), 3);
    assert_eq!(reveal.cards[0].card_key, "exploding_kitten");
    assert_eq!(reveal.cards[1].card_key, "attack");
    assert_eq!(reveal.cards[2].card_key, "favor");

    // Bot memory populated privately for p0.
    assert_eq!(state.bot_future_memory.get(&pid(0)).unwrap().len(), 3);
    assert_privacy(&game, &state);

    // Shuffle preserves exact card multiset and clears bot_future_memory.
    let mut before_multiset = state.deck.clone();
    before_multiset.sort();
    game.apply_action(
        &mut state,
        &pid(0),
        EkAction::PlayCard {
            card: EkCardKind::Shuffle,
        },
    )
    .unwrap();
    let mut after_multiset = state.deck.clone();
    after_multiset.sort();
    assert_eq!(before_multiset, after_multiset);
    assert!(state.bot_future_memory.is_empty());

    // SeeFuture with fewer than 3 cards returns all remaining cards cleanly.
    state.deck = vec![EkCardKind::ExplodingKitten, EkCardKind::CatMelon];
    state.hands[0].push(EkCardKind::SeeFuture);
    let events2 = game
        .apply_action(
            &mut state,
            &pid(0),
            EkAction::PlayCard {
                card: EkCardKind::SeeFuture,
            },
        )
        .unwrap();
    let reveal2 = events2
        .iter()
        .find_map(|e| e.private_reveal.as_ref())
        .unwrap();
    assert_eq!(reveal2.cards.len(), 2);
}

#[test]
fn combos_2_3_and_5_cards_plus_disabled_check() {
    let game = ExplodingKittensGame;
    let mut state = fresh_custom_state(
        2,
        vec![
            vec![
                EkCardKind::CatTaco,
                EkCardKind::CatTaco,
                EkCardKind::CatMelon,
                EkCardKind::CatMelon,
                EkCardKind::CatMelon,
            ],
            vec![EkCardKind::Defuse, EkCardKind::Attack],
        ],
        vec![EkCardKind::ExplodingKitten, EkCardKind::Skip],
        vec![EkCardKind::Skip, EkCardKind::Favor],
        EkRules::default(),
    );

    // 2-card combo random steal.
    let events = game
        .apply_action(
            &mut state,
            &pid(0),
            EkAction::PlayCombo {
                cards: vec![EkCardKind::CatTaco, EkCardKind::CatTaco],
                target_player: Some(pid(1)),
                named_card: None,
                discard_index: None,
            },
        )
        .unwrap();
    assert_eq!(state.hands[1].len(), 1);
    assert_eq!(state.hands[0].len(), 4);
    assert!(events.iter().any(|e| e.private_reveal.is_some()));

    // 3-card combo (two-step: omit named_card -> Combo3Guess).
    game.apply_action(
        &mut state,
        &pid(0),
        EkAction::PlayCombo {
            cards: vec![
                EkCardKind::CatMelon,
                EkCardKind::CatMelon,
                EkCardKind::CatMelon,
            ],
            target_player: Some(pid(1)),
            named_card: None,
            discard_index: None,
        },
    )
    .unwrap();
    assert_eq!(
        state.phase,
        EkPhase::Combo3Guess {
            requester: pid(0),
            target_player: pid(1),
        }
    );
    let remaining_card = state.hands[1][0];
    game.apply_action(
        &mut state,
        &pid(0),
        EkAction::GuessComboCard {
            card: remaining_card,
        },
    )
    .unwrap();
    assert_eq!(state.phase, EkPhase::PlayerTurn);
    assert!(state.hands[1].is_empty());

    // 5-different combo cannot reclaim any of the 5 cards just played!
    let mut state5 = fresh_custom_state(
        2,
        vec![
            vec![
                EkCardKind::CatTaco,
                EkCardKind::CatMelon,
                EkCardKind::CatPotato,
                EkCardKind::CatBeard,
                EkCardKind::CatRainbow,
            ],
            vec![EkCardKind::Defuse],
        ],
        vec![EkCardKind::ExplodingKitten],
        vec![EkCardKind::Skip, EkCardKind::Attack],
        EkRules::default(),
    );
    // Reject discard_index pointing past pre-combo discard len.
    assert!(matches!(
        game.apply_action(
            &mut state5,
            &pid(0),
            EkAction::PlayCombo {
                cards: vec![
                    EkCardKind::CatTaco,
                    EkCardKind::CatMelon,
                    EkCardKind::CatPotato,
                    EkCardKind::CatBeard,
                    EkCardKind::CatRainbow,
                ],
                target_player: None,
                named_card: None,
                discard_index: Some(2),
            },
        ),
        Err(GameActionError::InvalidTarget(_))
    ));
    // Valid two-step Combo5Pick.
    game.apply_action(
        &mut state5,
        &pid(0),
        EkAction::PlayCombo {
            cards: vec![
                EkCardKind::CatTaco,
                EkCardKind::CatMelon,
                EkCardKind::CatPotato,
                EkCardKind::CatBeard,
                EkCardKind::CatRainbow,
            ],
            target_player: None,
            named_card: None,
            discard_index: None,
        },
    )
    .unwrap();
    assert_eq!(
        state5.phase,
        EkPhase::Combo5Pick {
            requester: pid(0),
            eligible_len: 2,
        }
    );
    assert!(matches!(
        game.apply_action(
            &mut state5,
            &pid(0),
            EkAction::PickDiscardCard { discard_index: 2 }
        ),
        Err(GameActionError::InvalidTarget(_))
    ));
    game.apply_action(
        &mut state5,
        &pid(0),
        EkAction::PickDiscardCard { discard_index: 1 },
    )
    .unwrap();
    assert_eq!(state5.hands[0], vec![EkCardKind::Attack]);

    // Combos disabled rule rejects PlayCombo.
    let mut disabled = fresh_custom_state(
        2,
        vec![
            vec![EkCardKind::CatTaco, EkCardKind::CatTaco],
            vec![EkCardKind::Defuse],
        ],
        vec![EkCardKind::ExplodingKitten],
        vec![],
        EkRules {
            combos_enabled: false,
            ..EkRules::default()
        },
    );
    assert!(matches!(
        game.apply_action(
            &mut disabled,
            &pid(0),
            EkAction::PlayCombo {
                cards: vec![EkCardKind::CatTaco, EkCardKind::CatTaco],
                target_player: Some(pid(1)),
                named_card: None,
                discard_index: None,
            },
        ),
        Err(GameActionError::RuleViolation(_))
    ));
}

#[test]
fn strict_turn_based_nope_yup_nope_chain_zero_timer() {
    let game = ExplodingKittensGame;
    let mut state = fresh_custom_state(
        3,
        vec![
            vec![EkCardKind::Attack, EkCardKind::Nope],
            vec![EkCardKind::Nope, EkCardKind::Nope],
            vec![EkCardKind::Nope],
        ],
        vec![
            EkCardKind::CatMelon,
            EkCardKind::ExplodingKitten,
            EkCardKind::ExplodingKitten,
        ],
        vec![],
        EkRules::default(),
    );

    // A plays Attack -> awaiting_nope_players = [B, C] (excludes A).
    game.apply_action(
        &mut state,
        &pid(0),
        EkAction::PlayCard {
            card: EkCardKind::Attack,
        },
    )
    .unwrap();
    assert_eq!(state.phase, EkPhase::NopeWindow);
    assert_eq!(state.awaiting_nope_players, vec![pid(1), pid(2)]);
    assert!(!game.project_for_player(&state, Some(&pid(0))).can_nope);
    assert!(game.project_for_player(&state, Some(&pid(1))).can_nope);
    assert!(game.project_for_player(&state, Some(&pid(2))).can_nope);
    assert!(matches!(
        game.apply_action(&mut state, &pid(0), EkAction::PlayNope),
        Err(GameActionError::NotYourTurn)
    ));

    // B slams NOPE (nope_count = 1, odd => cancelled). A and C may respond!
    let ev1 = game
        .apply_action(&mut state, &pid(1), EkAction::PlayNope)
        .unwrap();
    assert_eq!(ev1[0].sfx, SfxCue::NopeInterrupt);
    assert_eq!(state.phase, EkPhase::NopeWindow);
    assert_eq!(state.awaiting_nope_players, vec![pid(0), pid(2)]);
    let p0_view = game.project_for_player(&state, Some(&pid(0)));
    assert!(p0_view.can_nope);
    assert_eq!(p0_view.nope_count, 1);
    assert!(p0_view.pending_action.as_ref().unwrap().currently_cancelled);

    let scene1 = game.project_table_scene(&state);
    assert_eq!(scene1.seats[1].status_badge.as_deref(), Some("NOPE!"));
    assert_eq!(scene1.seats[0].status_badge.as_deref(), Some("NOPE?"));
    assert_eq!(scene1.center_cards.len(), 2); // Attack + 1 Nope

    // A passes; awaiting drops to [C].
    game.apply_action(&mut state, &pid(0), EkAction::PassNope)
        .unwrap();
    assert_eq!(state.phase, EkPhase::NopeWindow);
    assert_eq!(state.awaiting_nope_players, vec![pid(2)]);

    // C slams YUP (nope_count = 2, even => revived!). Resets awaiting to ALL other alive Nope-holders: [A, B]!
    let ev2 = game
        .apply_action(&mut state, &pid(2), EkAction::PlayNope)
        .unwrap();
    assert_eq!(ev2[0].sfx, SfxCue::NopeInterrupt);
    assert_eq!(state.phase, EkPhase::NopeWindow);
    assert_eq!(state.awaiting_nope_players, vec![pid(0), pid(1)]);
    assert_eq!(game.project_for_player(&state, Some(&pid(1))).nope_count, 2);
    assert!(
        !game
            .project_for_player(&state, Some(&pid(1)))
            .pending_action
            .as_ref()
            .unwrap()
            .currently_cancelled
    );
    assert_eq!(
        game.project_table_scene(&state).seats[2]
            .status_badge
            .as_deref(),
        Some("YUP!")
    );

    // A passes; B slams NOPE again (nope_count = 3, odd => cancelled!). A still has 1 Nope -> awaiting = [A]!
    game.apply_action(&mut state, &pid(0), EkAction::PassNope)
        .unwrap();
    let ev3 = game
        .apply_action(&mut state, &pid(1), EkAction::PlayNope)
        .unwrap();
    assert_eq!(ev3[0].sfx, SfxCue::NopeInterrupt);
    assert_eq!(state.phase, EkPhase::NopeWindow);
    assert_eq!(state.awaiting_nope_players, vec![pid(0)]);

    // A passes -> stack resolves! 3 is odd => Attack cancelled! Still A's turn with turns_owed = 1.
    let ev4 = game
        .apply_action(&mut state, &pid(0), EkAction::PassNope)
        .unwrap();
    assert_eq!(ev4[0].sfx, SfxCue::Penalty);
    assert_eq!(state.phase, EkPhase::PlayerTurn);
    assert_eq!(state.active_player_idx, 0);
    assert_eq!(state.turns_owed, 1);
    assert_eq!(state.discard.len(), 4); // Attack + 3 Nopes
}

#[test]
fn nope_edge_cases_noped_see_future_and_empty_favor_target() {
    let game = ExplodingKittensGame;

    // 1. Noped See the Future MUST NOT emit PrivateRevealEvent.
    let mut state = fresh_custom_state(
        2,
        vec![vec![EkCardKind::SeeFuture], vec![EkCardKind::Nope]],
        vec![
            EkCardKind::ExplodingKitten,
            EkCardKind::Attack,
            EkCardKind::Skip,
        ],
        vec![],
        EkRules::default(),
    );
    let ev_play = game
        .apply_action(
            &mut state,
            &pid(0),
            EkAction::PlayCard {
                card: EkCardKind::SeeFuture,
            },
        )
        .unwrap();
    assert!(ev_play.iter().all(|e| e.private_reveal.is_none()));
    assert_eq!(state.phase, EkPhase::NopeWindow);

    let ev_nope = game
        .apply_action(&mut state, &pid(1), EkAction::PlayNope)
        .unwrap();
    // p0 has no Nope, so window auto-resolves cancelled with zero reveal.
    assert_eq!(state.phase, EkPhase::PlayerTurn);
    assert!(ev_nope.iter().all(|e| e.private_reveal.is_none()));
    assert!(state.bot_future_memory.is_empty());

    // 2. Favor target spends their LAST card (a Nope) against Favor, then requester YUPs it back.
    //    Should resolve gracefully with no deadlock!
    let mut favor_state = fresh_custom_state(
        2,
        vec![
            vec![EkCardKind::Favor, EkCardKind::Nope],
            vec![EkCardKind::Nope],
        ],
        vec![EkCardKind::ExplodingKitten, EkCardKind::Skip],
        vec![],
        EkRules::default(),
    );
    game.apply_action(
        &mut favor_state,
        &pid(0),
        EkAction::PlayFavor {
            target_player: pid(1),
        },
    )
    .unwrap();
    game.apply_action(&mut favor_state, &pid(1), EkAction::PlayNope)
        .unwrap();
    assert!(favor_state.hands[1].is_empty());
    assert_eq!(favor_state.phase, EkPhase::NopeWindow);
    let ev_yup = game
        .apply_action(&mut favor_state, &pid(0), EkAction::PlayNope)
        .unwrap();
    assert_eq!(favor_state.phase, EkPhase::PlayerTurn);
    assert!(ev_yup.iter().any(|e| e.summary.contains("no cards left")));
}

#[test]
fn serde_round_trips_and_table_scene_fan_cap() {
    let actions = vec![
        EkAction::PlayCard {
            card: EkCardKind::Attack,
        },
        EkAction::PlayFavor {
            target_player: pid(1),
        },
        EkAction::PlayCombo {
            cards: vec![EkCardKind::CatTaco, EkCardKind::CatTaco],
            target_player: Some(pid(2)),
            named_card: None,
            discard_index: None,
        },
        EkAction::DrawCard,
        EkAction::PlayNope,
        EkAction::PassNope,
        EkAction::GiveFavorCard {
            card: EkCardKind::CatMelon,
        },
        EkAction::InsertKitten { position: 3 },
        EkAction::GuessComboCard {
            card: EkCardKind::Defuse,
        },
        EkAction::PickDiscardCard { discard_index: 0 },
    ];
    for action in actions {
        let json = serde_json::to_string(&action).unwrap();
        let decoded: EkAction = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, action);
    }

    // Fan cap: 12 cards in hand -> 10 face-down backs projected in TableSceneSpec.
    let game = ExplodingKittensGame;
    let state = fresh_custom_state(
        2,
        vec![vec![EkCardKind::CatTaco; 12], vec![EkCardKind::Defuse]],
        vec![EkCardKind::ExplodingKitten],
        vec![],
        EkRules::default(),
    );
    let scene = game.project_table_scene(&state);
    assert_eq!(scene.seats[0].layout, SeatCardLayout::Fan);
    assert_eq!(scene.seats[0].cards.len(), 10);
    assert_eq!(scene.seats[1].cards.len(), 1);

    let pview: EkPlayerView = serde_json::from_str(
        &serde_json::to_string(&game.project_for_player(&state, Some(&pid(0)))).unwrap(),
    )
    .unwrap();
    assert_eq!(pview.your_hand.len(), 12);

    let tvview: EkTvView =
        serde_json::from_str(&serde_json::to_string(&game.project_for_tv(&state)).unwrap())
            .unwrap();
    assert_eq!(tvview.players[0].hand_count, 12);
    assert_privacy(&game, &state);
}

#[test]
fn deterministic_replay_matches_identically() {
    let game = ExplodingKittensGame;
    let rules = EkRules::default().to_map();
    let run = |seed| {
        let mut state = game.new_match(&make_players(4), &rules, seed).unwrap();
        let mut step = 0u64;
        while state.phase != EkPhase::GameOver {
            step += 1;
            let actor = next_bot_actor(&state);
            let action = game.bot_decide(&mut state, &actor, seed ^ step).unwrap();
            game.apply_action(&mut state, &actor, action).unwrap();
        }
        (step, state.winner_ids, state.discard.len())
    };
    assert_eq!(run(0xDEAD_BEEF), run(0xDEAD_BEEF));
}

fn next_bot_actor(state: &EkState) -> PlayerId {
    match &state.phase {
        EkPhase::PlayerTurn => state.players[state.active_player_idx].id.clone(),
        EkPhase::NopeWindow => state.awaiting_nope_players[0].clone(),
        EkPhase::FavorGiveCard { target_player, .. } => target_player.clone(),
        EkPhase::DefuseInsert { player } => player.clone(),
        EkPhase::Combo3Guess { requester, .. } => requester.clone(),
        EkPhase::Combo5Pick { requester, .. } => requester.clone(),
        EkPhase::RoundEnd | EkPhase::GameOver => unreachable!("no actor in terminal phase"),
    }
}

#[test]
fn fuzz_200_bot_games_all_presets_and_player_counts_2_to_8() {
    let game = ExplodingKittensGame;
    let presets = built_in_presets();

    let mut total_rounds = 0usize;
    let mut total_actions = 0usize;
    let mut total_defuses = 0usize;
    let mut total_explosions = 0usize;
    let mut total_nopes = 0usize;
    let mut total_favors = 0usize;
    let mut total_combos = 0usize;
    let mut total_see_future = 0usize;
    let mut total_attacks = 0usize;
    let mut total_skips = 0usize;
    let mut total_shuffles = 0usize;
    let mut max_steps = 0usize;
    let mut count_per_seats: BTreeMap<usize, usize> = BTreeMap::new();

    for game_idx in 0..200usize {
        let preset = &presets[game_idx % presets.len()];
        let player_count = 2 + (game_idx % 7); // 2, 3, 4, 5, 6, 7, 8
        *count_per_seats.entry(player_count).or_default() += 1;
        let seed = 50_000 + game_idx as u64 * 12_347;

        let mut state = game
            .new_match(&make_players(player_count), &preset.values, seed)
            .expect("new_match");
        assert_conservation(&state);
        assert_privacy(&game, &state);

        let mut steps = 0usize;
        while state.phase != EkPhase::GameOver {
            steps += 1;
            assert!(
                steps < 5_000,
                "potential deadlock in game {game_idx} (preset={}, players={player_count}, round={}, phase={:?}, deck={}, turns_owed={})",
                preset.id,
                state.round_number,
                state.phase,
                state.deck.len(),
                state.turns_owed
            );

            if state.phase == EkPhase::RoundEnd {
                total_rounds += 1;
                game.start_next_round(&mut state, seed.wrapping_add(steps as u64 * 31))
                    .expect("start_next_round");
                assert_conservation(&state);
                continue;
            }

            let actor = next_bot_actor(&state);
            let action = game
                .bot_decide(&mut state, &actor, seed ^ (steps as u64))
                .expect("bot must produce a legal action");

            match &action {
                EkAction::PlayNope => total_nopes += 1,
                EkAction::PlayFavor { .. } => total_favors += 1,
                EkAction::PlayCombo { .. } => total_combos += 1,
                EkAction::PlayCard {
                    card: EkCardKind::SeeFuture,
                } => total_see_future += 1,
                EkAction::PlayCard {
                    card: EkCardKind::Attack,
                } => total_attacks += 1,
                EkAction::PlayCard {
                    card: EkCardKind::Skip,
                } => total_skips += 1,
                EkAction::PlayCard {
                    card: EkCardKind::Shuffle,
                } => total_shuffles += 1,
                _ => {}
            }

            if steps <= 6 {
                let json = serde_json::to_string(&action).unwrap();
                let decoded: EkAction = serde_json::from_str(&json).unwrap();
                assert_eq!(decoded, action);
            }

            let events = game
                .apply_action(&mut state, &actor, action)
                .unwrap_or_else(|e| {
                    panic!("bot produced invalid action in game {game_idx} step {steps}: {e}")
                });
            total_actions += 1;

            for ev in &events {
                if ev.sfx == SfxCue::Defuse {
                    total_defuses += 1;
                } else if ev.sfx == SfxCue::Explosion {
                    total_explosions += 1;
                }
            }

            assert_conservation(&state);
            if steps.is_multiple_of(15) {
                assert_privacy(&game, &state);
            }
        }

        total_rounds += 1;
        assert_eq!(state.winner_ids.len(), 1);
        max_steps = max_steps.max(steps);
    }

    assert_eq!(count_per_seats.len(), 7);
    assert!(total_explosions > 0);
    assert!(total_defuses > 0);
    assert!(total_nopes > 0);
    assert!(total_see_future > 0);
    assert!(total_attacks > 0);
    assert!(total_skips > 0);
    assert!(total_shuffles > 0);
    assert!(total_favors > 0);
    assert!(total_combos > 0);

    println!(
        "EK 200-game fuzz: rounds={total_rounds}, actions={total_actions}, defuses={total_defuses}, \
         explosions={total_explosions}, nopes={total_nopes}, favors={total_favors}, combos={total_combos}, \
         see_future={total_see_future}, attacks={total_attacks}, skips={total_skips}, \
         shuffles={total_shuffles}, max_steps={max_steps}"
    );
}
