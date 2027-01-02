use crate::engine::{
    FLIP7_TARGET_COUNT, Flip7State, build_standard_deck, calculate_hand_score,
    count_distinct_numbers, has_number, has_second_chance, has_times_two,
};
use crate::rules::Flip7EndMode;
use crate::types::{ActionKind, Flip7Action, Flip7Card, Flip7Phase, ModifierKind};
use platform_core::PlayerId;
use rand::RngExt;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use std::collections::BTreeMap;

/// Chooses the next legal action for `bot_id` using only publicly visible cards and
/// unordered remaining-deck counts (never peeking at upcoming deck order).
pub fn bot_decide(state: &mut Flip7State, bot_id: &PlayerId, rng_seed: u64) -> Option<Flip7Action> {
    if state.phase != Flip7Phase::Playing {
        return None;
    }
    let bot_idx = state.players.iter().position(|p| &p.id == bot_id)?;
    let mut rng = ChaCha8Rng::seed_from_u64(rng_seed);

    if let Some(pending) = &state.pending_action {
        if pending.source_idx != bot_idx {
            return None;
        }
        let target_idx = choose_action_target(
            state,
            bot_idx,
            pending.action,
            &pending.valid_target_indices,
            &mut rng,
        );
        return Some(Flip7Action::AssignActionTarget {
            target_player: state.players[target_idx].id.clone(),
        });
    }

    if state.active_player_idx != bot_idx {
        return None;
    }

    let hand = &state.hands[bot_idx];
    let distinct_nums = count_distinct_numbers(hand);

    // Nothing to lose with zero numbers or when shielded by Second Chance.
    if distinct_nums == 0 || has_second_chance(hand) {
        return Some(Flip7Action::Hit);
    }

    let breakdown = calculate_hand_score(hand, false, state.rules.flip7_bonus);
    let current_score = f64::from(breakdown.total);

    // In score_limit mode, bank immediately if doing so locks in the target score ahead of rivals.
    if state.rules.end_mode == Flip7EndMode::ScoreLimit {
        let projected_total = state.total_scores[bot_idx].saturating_add(breakdown.total);
        let best_other_total = state
            .players
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != bot_idx)
            .map(|(i, _)| {
                let row = calculate_hand_score(&state.hands[i], false, state.rules.flip7_bonus);
                state.total_scores[i].saturating_add(row.total)
            })
            .max()
            .unwrap_or(0);
        if projected_total >= state.rules.target_score && projected_total > best_other_total {
            return Some(Flip7Action::Stay);
        }
    }

    let remaining_counts = remaining_card_histogram(state);
    let total_remaining: usize = remaining_counts.values().sum();
    if total_remaining == 0 {
        return Some(Flip7Action::Stay);
    }

    let mut ev_hit = 0.0f64;
    let mut bust_count = 0usize;
    let mult = if breakdown.has_x2 { 2.0 } else { 1.0 };

    for (&card, &count) in &remaining_counts {
        if count == 0 {
            continue;
        }
        let prob = count as f64 / total_remaining as f64;
        let next_value = match card {
            Flip7Card::Number(n) => {
                if has_number(hand, n) {
                    bust_count += count;
                    0.0
                } else {
                    let flip7_add = if distinct_nums + 1 >= FLIP7_TARGET_COUNT {
                        f64::from(state.rules.flip7_bonus)
                    } else {
                        0.0
                    };
                    current_score + f64::from(n) * mult + flip7_add
                }
            }
            Flip7Card::Modifier(ModifierKind::Times2) => {
                if breakdown.has_x2 {
                    current_score
                } else {
                    current_score + f64::from(breakdown.number_sum)
                }
            }
            Flip7Card::Modifier(m) => current_score + f64::from(m.plus_value()),
            Flip7Card::Action(ActionKind::SecondChance) => current_score + 12.0,
            Flip7Card::Action(ActionKind::FlipThree) => current_score + 6.0,
            Flip7Card::Action(ActionKind::Freeze) => current_score + 4.0,
        };
        ev_hit += prob * next_value;
    }

    let bust_prob = bust_count as f64 / total_remaining as f64;
    let jitter = rng.random_range(-1.5..=1.5);
    if ev_hit + jitter > current_score || (bust_prob < 0.14 && current_score < 32.0) {
        Some(Flip7Action::Hit)
    } else {
        Some(Flip7Action::Stay)
    }
}

fn choose_action_target(
    state: &Flip7State,
    bot_idx: usize,
    action: ActionKind,
    valid_targets: &[usize],
    rng: &mut ChaCha8Rng,
) -> usize {
    if valid_targets.len() == 1 {
        return valid_targets[0];
    }

    match action {
        ActionKind::SecondChance => {
            // Help the trailing valid player rather than feeding the leader.
            *valid_targets
                .iter()
                .min_by_key(|&&idx| {
                    let row =
                        calculate_hand_score(&state.hands[idx], false, state.rules.flip7_bonus);
                    (state.total_scores[idx], row.total, idx)
                })
                .unwrap_or(&valid_targets[0])
        }
        ActionKind::Freeze => {
            let opponents: Vec<usize> = valid_targets
                .iter()
                .copied()
                .filter(|&idx| idx != bot_idx)
                .collect();
            if let Some(&best_opp) = opponents.iter().max_by_key(|&&idx| {
                let row = calculate_hand_score(&state.hands[idx], false, state.rules.flip7_bonus);
                let threat = row.total
                    + u16::from(row.distinct_numbers as u8) * 4
                    + if row.has_x2 { 15 } else { 0 };
                (threat, state.total_scores[idx], std::cmp::Reverse(idx))
            }) {
                // Only freeze self if self has a huge unprotected row far beyond opponents.
                if valid_targets.contains(&bot_idx) {
                    let self_row =
                        calculate_hand_score(&state.hands[bot_idx], false, state.rules.flip7_bonus);
                    let opp_row = calculate_hand_score(
                        &state.hands[best_opp],
                        false,
                        state.rules.flip7_bonus,
                    );
                    if self_row.total >= 45
                        && !has_second_chance(&state.hands[bot_idx])
                        && opp_row.total < 15
                    {
                        return bot_idx;
                    }
                }
                best_opp
            } else {
                valid_targets[0]
            }
        }
        ActionKind::FlipThree => {
            let self_hand = &state.hands[bot_idx];
            if valid_targets.contains(&bot_idx)
                && has_second_chance(self_hand)
                && count_distinct_numbers(self_hand) <= 3
            {
                return bot_idx;
            }
            let opponents: Vec<usize> = valid_targets
                .iter()
                .copied()
                .filter(|&idx| idx != bot_idx)
                .collect();
            if !opponents.is_empty() {
                let best_score = opponents
                    .iter()
                    .map(|&idx| flip_three_danger_score(state, idx))
                    .max()
                    .unwrap_or(0);
                let tied: Vec<usize> = opponents
                    .into_iter()
                    .filter(|&idx| flip_three_danger_score(state, idx) == best_score)
                    .collect();
                tied[rng.random_range(0..tied.len())]
            } else {
                valid_targets[0]
            }
        }
    }
}

fn flip_three_danger_score(state: &Flip7State, idx: usize) -> i32 {
    let hand = &state.hands[idx];
    let row = calculate_hand_score(hand, false, state.rules.flip7_bonus);
    let shield_penalty = if has_second_chance(hand) { -25 } else { 0 };
    let x2_bonus = if has_times_two(hand) { 12 } else { 0 };
    i32::from(row.total) + (row.distinct_numbers as i32) * 7 + x2_bonus + shield_penalty
}

/// Computes unordered counts of cards NOT currently visible in hands or discard pile.
/// If the draw deck is currently empty (about to reshuffle discard), only hands are subtracted.
fn remaining_card_histogram(state: &Flip7State) -> BTreeMap<Flip7Card, usize> {
    let mut counts: BTreeMap<Flip7Card, usize> = BTreeMap::new();
    for card in build_standard_deck() {
        *counts.entry(card).or_insert(0) += 1;
    }

    for hand in &state.hands {
        for &card in hand {
            if let Some(c) = counts.get_mut(&card) {
                *c = c.saturating_sub(1);
            }
        }
    }

    if !state.deck.is_empty() {
        for &card in &state.discard {
            if let Some(c) = counts.get_mut(&card) {
                *c = c.saturating_sub(1);
            }
        }
    }

    counts
}
