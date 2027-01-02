use crate::engine::{EkState, next_alive_index, player_index};
use crate::types::{EkAction, EkCardKind, EkPhase, PendingActionKind};
use platform_core::PlayerId;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use std::collections::{BTreeMap, BTreeSet};

/// Max non-turn-ending plays a bot may attempt in one turn to prevent needless chaining.
const MAX_BOT_SIDE_ACTIONS_PER_TURN: u8 = 4;

/// Chooses the next legal action for `bot_id` using only public state, the bot's own hand,
/// and the bot's own private [`EkState::bot_future_memory`] from `See the Future`.
pub fn bot_decide(state: &mut EkState, bot_id: &PlayerId, rng_seed: u64) -> Option<EkAction> {
    let bot_idx = player_index(state, bot_id)?;
    if !state.alive[bot_idx] {
        return None;
    }
    let mut rng = ChaCha8Rng::seed_from_u64(rng_seed);

    match &state.phase {
        EkPhase::NopeWindow => decide_nope(state, bot_idx, bot_id, &mut rng),
        EkPhase::FavorGiveCard { target_player, .. } => {
            if target_player != bot_id {
                return None;
            }
            let card = choose_worst_card(&state.hands[bot_idx])?;
            Some(EkAction::GiveFavorCard { card })
        }
        EkPhase::DefuseInsert { player } => {
            if player != bot_id {
                return None;
            }
            let deck_len = state.deck.len();
            let position = if deck_len == 0 {
                0
            } else if rng.random_bool(0.35) {
                rng.random_range(0..=deck_len.min(2))
            } else {
                rng.random_range(0..=deck_len)
            };
            Some(EkAction::InsertKitten { position })
        }
        EkPhase::Combo3Guess { requester, .. } => {
            if requester != bot_id {
                return None;
            }
            Some(EkAction::GuessComboCard {
                card: choose_combo3_guess(&mut rng),
            })
        }
        EkPhase::Combo5Pick {
            requester,
            eligible_len,
        } => {
            if requester != bot_id {
                return None;
            }
            let discard_index = choose_best_discard_index(&state.discard, *eligible_len)?;
            Some(EkAction::PickDiscardCard { discard_index })
        }
        EkPhase::PlayerTurn => {
            if bot_idx != state.active_player_idx {
                return None;
            }
            Some(decide_turn(state, bot_idx, bot_id, &mut rng))
        }
        EkPhase::RoundEnd | EkPhase::GameOver => None,
    }
}

fn decide_nope(
    state: &EkState,
    bot_idx: usize,
    bot_id: &PlayerId,
    rng: &mut ChaCha8Rng,
) -> Option<EkAction> {
    if !state.awaiting_nope_players.contains(bot_id) {
        return None;
    }
    if !state.hands[bot_idx].contains(&EkCardKind::Nope) {
        return Some(EkAction::PassNope);
    }
    let Some(pending) = &state.pending_action else {
        return Some(EkAction::PassNope);
    };
    // Keep chains brisk so bot games never drag.
    if pending.nope_count >= 4 {
        return Some(EkAction::PassNope);
    }

    let is_cancelled = pending.nope_count % 2 == 1;
    let want_nope = if is_cancelled {
        // Consider YUP-ing our own cancelled high-value play.
        pending.requester_idx == bot_idx
            && matches!(
                pending.kind,
                PendingActionKind::Attack
                    | PendingActionKind::Skip
                    | PendingActionKind::Favor { .. }
                    | PendingActionKind::Combo2 { .. }
                    | PendingActionKind::Combo3 { .. }
                    | PendingActionKind::Combo5 { .. }
            )
            && rng.random_bool(0.35)
    } else {
        let targets_me = pending.kind.target_player() == Some(bot_id);
        let attack_hits_me = matches!(pending.kind, PendingActionKind::Attack)
            && next_alive_index(state, pending.requester_idx) == Some(bot_idx);

        if targets_me {
            rng.random_bool(0.30)
        } else if attack_hits_me {
            rng.random_bool(0.35)
        } else if matches!(
            pending.kind,
            PendingActionKind::SeeFuture | PendingActionKind::Shuffle | PendingActionKind::Skip
        ) {
            rng.random_bool(0.08)
        } else {
            rng.random_bool(0.12)
        }
    };

    Some(if want_nope {
        EkAction::PlayNope
    } else {
        EkAction::PassNope
    })
}

fn decide_turn(
    state: &EkState,
    bot_idx: usize,
    bot_id: &PlayerId,
    rng: &mut ChaCha8Rng,
) -> EkAction {
    let hand = &state.hands[bot_idx];
    let has = |card: EkCardKind| hand.contains(&card);
    let can_side_act = state.bot_actions_this_turn < MAX_BOT_SIDE_ACTIONS_PER_TURN;

    let known_top = state
        .bot_future_memory
        .get(bot_id)
        .and_then(|cards| cards.first().copied());

    // 1. If we KNOW the next card is an Exploding Kitten, dodge it!
    if known_top == Some(EkCardKind::ExplodingKitten) {
        if has(EkCardKind::Attack) {
            return EkAction::PlayCard {
                card: EkCardKind::Attack,
            };
        }
        if has(EkCardKind::Skip) {
            return EkAction::PlayCard {
                card: EkCardKind::Skip,
            };
        }
        if has(EkCardKind::Shuffle) && !state.bot_shuffled_this_turn && can_side_act {
            return EkAction::PlayCard {
                card: EkCardKind::Shuffle,
            };
        }
        return EkAction::DrawCard;
    }

    // 2. If we KNOW the next card is safe, draw confidently!
    if known_top.is_some() {
        return EkAction::DrawCard;
    }

    // 3. If under Attack (`turns_owed >= 2`), prefer escaping with Attack or Skip.
    if state.turns_owed >= 2 {
        if has(EkCardKind::Attack) && rng.random_bool(0.75) {
            return EkAction::PlayCard {
                card: EkCardKind::Attack,
            };
        }
        if has(EkCardKind::SeeFuture) && can_side_act && rng.random_bool(0.50) {
            return EkAction::PlayCard {
                card: EkCardKind::SeeFuture,
            };
        }
        if has(EkCardKind::Skip) && rng.random_bool(0.75) {
            return EkAction::PlayCard {
                card: EkCardKind::Skip,
            };
        }
        return EkAction::DrawCard;
    }

    let deck_len = state.deck.len().max(1);
    let kittens = state.exploding_kittens_in_deck();
    let danger = kittens as f64 / deck_len as f64;

    // 4. Peek with See the Future when danger rises.
    if has(EkCardKind::SeeFuture) && can_side_act && danger >= 0.14 && rng.random_bool(0.55) {
        return EkAction::PlayCard {
            card: EkCardKind::SeeFuture,
        };
    }

    // 5. Try smart combos if enabled and below action cap.
    if state.rules.combos_enabled
        && can_side_act
        && state.bot_actions_this_turn < 3
        && let Some(combo_action) = maybe_play_combo(state, bot_idx, rng)
    {
        return combo_action;
    }

    // 6. Occasionally play Favor on the opponent with the largest hand.
    if has(EkCardKind::Favor)
        && can_side_act
        && hand.len() <= 10
        && rng.random_bool(0.28)
        && let Some(target_player) = richest_opponent_with_cards(state, bot_idx)
    {
        return EkAction::PlayFavor { target_player };
    }

    // 7. Defensive plays proportional to kitten probability.
    if danger >= 0.25 && has(EkCardKind::Attack) && rng.random_bool(0.45) {
        return EkAction::PlayCard {
            card: EkCardKind::Attack,
        };
    }
    if danger >= 0.25 && has(EkCardKind::Skip) && rng.random_bool(0.40) {
        return EkAction::PlayCard {
            card: EkCardKind::Skip,
        };
    }
    if danger >= 0.35
        && has(EkCardKind::Shuffle)
        && !state.bot_shuffled_this_turn
        && can_side_act
        && rng.random_bool(0.25)
    {
        return EkAction::PlayCard {
            card: EkCardKind::Shuffle,
        };
    }

    EkAction::DrawCard
}

fn maybe_play_combo(state: &EkState, bot_idx: usize, rng: &mut ChaCha8Rng) -> Option<EkAction> {
    let hand = &state.hands[bot_idx];
    let mut counts: BTreeMap<EkCardKind, usize> = BTreeMap::new();
    for &card in hand {
        *counts.entry(card).or_default() += 1;
    }

    if let Some(target_player) = richest_opponent_with_cards(state, bot_idx) {
        // 3-of-a-kind cat card steal
        if let Some((&cat, _)) = counts.iter().find(|(k, v)| k.is_cat() && **v >= 3)
            && rng.random_bool(0.55)
        {
            return Some(EkAction::PlayCombo {
                cards: vec![cat, cat, cat],
                target_player: Some(target_player),
                named_card: Some(choose_combo3_guess(rng)),
                discard_index: None,
            });
        }
        // 2-of-a-kind cat card steal
        if let Some((&cat, _)) = counts.iter().find(|(k, v)| k.is_cat() && **v >= 2)
            && rng.random_bool(0.48)
        {
            return Some(EkAction::PlayCombo {
                cards: vec![cat, cat],
                target_player: Some(target_player),
                named_card: None,
                discard_index: None,
            });
        }
    }

    // 5-different combo if discard contains a high-value card worth reclaiming.
    if !state.discard.is_empty() && rng.random_bool(0.40) {
        let mut unique_cats: Vec<EkCardKind> = Vec::new();
        let mut seen = BTreeSet::new();
        for &c in hand {
            if c.is_cat() && seen.insert(c) {
                unique_cats.push(c);
            }
        }
        if unique_cats.len() == 5
            && let Some(discard_index) =
                choose_best_discard_index(&state.discard, state.discard.len())
            && matches!(
                state.discard[discard_index],
                EkCardKind::Defuse | EkCardKind::Attack | EkCardKind::Nope | EkCardKind::Skip
            )
        {
            return Some(EkAction::PlayCombo {
                cards: unique_cats,
                target_player: None,
                named_card: None,
                discard_index: Some(discard_index),
            });
        }
    }

    None
}

fn richest_opponent_with_cards(state: &EkState, bot_idx: usize) -> Option<PlayerId> {
    state
        .players
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != bot_idx && state.alive[*i] && !state.hands[*i].is_empty())
        .max_by_key(|(i, _)| (state.hands[*i].len(), usize::MAX - *i))
        .map(|(_, p)| p.id.clone())
}

fn choose_worst_card(hand: &[EkCardKind]) -> Option<EkCardKind> {
    let mut counts: BTreeMap<EkCardKind, usize> = BTreeMap::new();
    for &c in hand {
        *counts.entry(c).or_default() += 1;
    }

    hand.iter().copied().min_by_key(|&card| {
        let count = counts.get(&card).copied().unwrap_or(1);
        match card {
            c if c.is_cat() && count == 1 => 0u8,
            c if c.is_cat() => 1,
            EkCardKind::Shuffle => 2,
            EkCardKind::SeeFuture => 3,
            EkCardKind::Favor => 4,
            EkCardKind::Skip => 5,
            EkCardKind::Attack => 6,
            EkCardKind::Nope => 7,
            EkCardKind::Defuse => 9,
            EkCardKind::ExplodingKitten => 10,
            _ => 8,
        }
    })
}

fn choose_combo3_guess(rng: &mut ChaCha8Rng) -> EkCardKind {
    let roll: u8 = rng.random_range(0..100);
    if roll < 60 {
        EkCardKind::Defuse
    } else if roll < 82 {
        EkCardKind::Nope
    } else if roll < 94 {
        EkCardKind::Attack
    } else {
        EkCardKind::Skip
    }
}

fn choose_best_discard_index(discard: &[EkCardKind], eligible_len: usize) -> Option<usize> {
    let limit = eligible_len.min(discard.len());
    if limit == 0 {
        return None;
    }
    (0..limit).max_by_key(|&idx| match discard[idx] {
        EkCardKind::Defuse => 100u8,
        EkCardKind::Attack => 90,
        EkCardKind::Nope => 80,
        EkCardKind::Skip => 70,
        EkCardKind::SeeFuture => 60,
        EkCardKind::Favor => 50,
        EkCardKind::Shuffle => 40,
        EkCardKind::CatTaco
        | EkCardKind::CatMelon
        | EkCardKind::CatPotato
        | EkCardKind::CatBeard
        | EkCardKind::CatRainbow => 10,
        EkCardKind::ExplodingKitten => 0,
    })
}
