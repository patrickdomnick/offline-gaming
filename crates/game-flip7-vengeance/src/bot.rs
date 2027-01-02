use crate::engine::{
    PendingTask, VengeanceState, build_standard_deck, compute_line_score, holds_special_zero,
    line_contains_key, number_key, unique_number_count, valid_modifier_target_indices,
    valid_unbusted_indices,
};
use crate::types::{PlayerRoundStatus, VengeanceAction, VengeanceCard, VengeancePhase};
use platform_core::PlayerId;
use rand::RngExt;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use std::collections::BTreeMap;

/// Chooses the next legal action for `bot_id` using strictly public information
/// (never inspecting the draw deck order).
pub fn bot_decide(
    state: &mut VengeanceState,
    bot_id: &PlayerId,
    rng_seed: u64,
) -> Option<VengeanceAction> {
    if state.phase != VengeancePhase::Playing {
        return None;
    }
    let bot_idx = state.players.iter().position(|p| &p.id == bot_id)?;
    let mut rng = ChaCha8Rng::seed_from_u64(rng_seed);

    if let Some(task) = state.pending_stack.last() {
        return decide_pending(state, bot_idx, task, &mut rng);
    }

    if bot_idx != state.active_player_idx || state.statuses[bot_idx] != PlayerRoundStatus::Active {
        return None;
    }

    let line = &state.lines[bot_idx];
    // Mandatory hit while holding The Zero.
    if holds_special_zero(line) {
        return Some(VengeanceAction::Hit);
    }

    let uniq = unique_number_count(line);
    if uniq <= 2 {
        return Some(VengeanceAction::Hit);
    }

    let current_score =
        compute_line_score(line, PlayerRoundStatus::Active, &state.rules, 0).round_delta;
    if current_score <= 0 {
        return Some(VengeanceAction::Hit);
    }

    let bust_prob = estimate_bust_probability(state, bot_idx);
    if bust_prob <= 0.001 {
        return Some(VengeanceAction::Hit);
    }

    let best_opp_total = state
        .players
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != bot_idx)
        .map(|(i, _)| projected_total(state, i))
        .max()
        .unwrap_or(0);
    let my_total = state.total_scores[bot_idx] + current_score;
    let behind = best_opp_total - my_total;

    let mut threshold = 27.0 + rng.random_range(-3.0..=3.0);
    if behind >= 35 {
        threshold += 8.0;
    }
    if uniq == 6 && bust_prob < 0.55 {
        // One unique card away from Flip 7!
        return Some(VengeanceAction::Hit);
    }
    if uniq == 5 && bust_prob < 0.36 {
        return Some(VengeanceAction::Hit);
    }

    if (current_score as f32) < threshold && bust_prob < 0.42 {
        Some(VengeanceAction::Hit)
    } else {
        Some(VengeanceAction::Stay)
    }
}

fn decide_pending(
    state: &VengeanceState,
    bot_idx: usize,
    task: &PendingTask,
    rng: &mut ChaCha8Rng,
) -> Option<VengeanceAction> {
    match *task {
        PendingTask::AssignModifier { actor_idx, card } => {
            if actor_idx != bot_idx {
                return None;
            }
            let valid = valid_modifier_target_indices(state);
            let opponents: Vec<usize> = valid.iter().copied().filter(|&i| i != bot_idx).collect();
            let pool = if opponents.is_empty() {
                &valid
            } else {
                &opponents
            };
            let target_idx = pool.iter().copied().max_by_key(|&i| {
                let round_pts =
                    compute_line_score(&state.lines[i], state.statuses[i], &state.rules, 0)
                        .round_delta;
                let impact = if card == VengeanceCard::Div2 {
                    let num_sum: i32 = state.lines[i]
                        .iter()
                        .filter_map(|c| c.numeric_value())
                        .sum();
                    if state.statuses[i] == PlayerRoundStatus::Busted
                        || holds_special_zero(&state.lines[i])
                    {
                        0
                    } else {
                        num_sum / 2
                    }
                } else {
                    10
                };
                (
                    impact,
                    projected_total(state, i),
                    round_pts,
                    rng.random_range(0..100),
                )
            })?;
            Some(VengeanceAction::AssignModifier {
                target_player: state.players[target_idx].id.clone(),
            })
        }
        PendingTask::AssignActionTarget { actor_idx, card } => {
            if actor_idx != bot_idx {
                return None;
            }
            let valid = valid_unbusted_indices(state);
            let opponents: Vec<usize> = valid.iter().copied().filter(|&i| i != bot_idx).collect();
            let pool = if opponents.is_empty() {
                &valid
            } else {
                &opponents
            };
            let target_idx = pool.iter().copied().max_by_key(|&i| {
                let uniq = unique_number_count(&state.lines[i]) as i32;
                let round_pts =
                    compute_line_score(&state.lines[i], state.statuses[i], &state.rules, 0)
                        .round_delta;
                let stayed_bonus =
                    if state.statuses[i] == PlayerRoundStatus::Stayed && round_pts >= 15 {
                        18
                    } else {
                        0
                    };
                // Slightly prefer busting 4-5 card players over handing a 6-card player an easy single flip.
                let flip7_risk = if card == VengeanceCard::JustOneMore && uniq == 6 {
                    -8
                } else {
                    0
                };
                (
                    uniq * 10 + stayed_bonus + flip7_risk + round_pts / 2,
                    projected_total(state, i),
                    rng.random_range(0..100),
                )
            })?;
            Some(VengeanceAction::AssignActionTarget {
                target_player: state.players[target_idx].id.clone(),
            })
        }
        PendingTask::ResolveSteal { actor_idx, .. } => {
            if actor_idx != bot_idx {
                return None;
            }
            let mut best: Option<(i32, usize, usize)> = None;
            for target_idx in 0..state.players.len() {
                if target_idx == bot_idx {
                    continue;
                }
                let leader_bonus = projected_total(state, target_idx) / 20;
                for (card_idx, &card) in state.lines[target_idx].iter().enumerate() {
                    let value = score_card_gain(state, bot_idx, card) + leader_bonus;
                    let candidate = (value, target_idx, card_idx);
                    if best.is_none_or(|b| candidate.0 > b.0) {
                        best = Some(candidate);
                    }
                }
            }
            let (_, target_idx, card_idx) = best?;
            Some(VengeanceAction::ResolveSteal {
                target_player: state.players[target_idx].id.clone(),
                card_idx,
            })
        }
        PendingTask::ResolveSwap { actor_idx, .. } => {
            if actor_idx != bot_idx {
                return None;
            }
            let mut best: Option<(i32, usize, usize, usize, usize)> = None;
            if !state.lines[bot_idx].is_empty() {
                for (own_idx, &own_card) in state.lines[bot_idx].iter().enumerate() {
                    for opp_idx in 0..state.players.len() {
                        if opp_idx == bot_idx {
                            continue;
                        }
                        for (opp_card_idx, &opp_card) in state.lines[opp_idx].iter().enumerate() {
                            let my_delta = evaluate_swap_for(state, bot_idx, own_card, opp_card);
                            let opp_delta = evaluate_swap_for(state, opp_idx, opp_card, own_card);
                            let leader_weight =
                                if state.statuses[opp_idx] != PlayerRoundStatus::Busted {
                                    1
                                } else {
                                    0
                                };
                            let score = my_delta * 2 - opp_delta * leader_weight;
                            let cand = (score, bot_idx, own_idx, opp_idx, opp_card_idx);
                            if best.is_none_or(|b| cand.0 > b.0) {
                                best = Some(cand);
                            }
                        }
                    }
                }
            } else {
                // Bot holds no cards: swap between two opponents to hurt the leader.
                let holders: Vec<usize> = (0..state.players.len())
                    .filter(|&i| i != bot_idx && !state.lines[i].is_empty())
                    .collect();
                for &a in &holders {
                    for &b in &holders {
                        if a >= b {
                            continue;
                        }
                        for (ca_idx, &ca) in state.lines[a].iter().enumerate() {
                            for (cb_idx, &cb) in state.lines[b].iter().enumerate() {
                                let (leader, l_idx, l_card, other, o_idx, o_card) =
                                    if projected_total(state, a) >= projected_total(state, b) {
                                        (a, ca_idx, ca, b, cb_idx, cb)
                                    } else {
                                        (b, cb_idx, cb, a, ca_idx, ca)
                                    };
                                let score = -evaluate_swap_for(state, leader, l_card, o_card);
                                let cand = (score, leader, l_idx, other, o_idx);
                                if best.is_none_or(|prev| cand.0 > prev.0) {
                                    best = Some(cand);
                                }
                            }
                        }
                    }
                }
            }
            let (_, pa, ca, pb, cb) = best?;
            Some(VengeanceAction::ResolveSwap {
                player_a: state.players[pa].id.clone(),
                card_a_idx: ca,
                player_b: state.players[pb].id.clone(),
                card_b_idx: cb,
            })
        }
        PendingTask::ResolveDiscard { actor_idx, .. } => {
            if actor_idx != bot_idx {
                return None;
            }
            let mut best: Option<(i32, usize, usize)> = None;
            // Consider shedding a harmful card from own line first.
            for (c_idx, &card) in state.lines[bot_idx].iter().enumerate() {
                let relief = match card {
                    VengeanceCard::SpecialZero
                        if unique_number_count(&state.lines[bot_idx]) < 6 =>
                    {
                        40
                    }
                    VengeanceCard::Div2 => {
                        let sum: i32 = state.lines[bot_idx]
                            .iter()
                            .filter_map(|c| c.numeric_value())
                            .sum();
                        sum / 2 + 12
                    }
                    VengeanceCard::Minus { value } => i32::from(value) * 2 + 8,
                    _ => -100,
                };
                if best.is_none_or(|b| relief > b.0) {
                    best = Some((relief, bot_idx, c_idx));
                }
            }
            // Also evaluate stripping an opponent's best card.
            for opp_idx in 0..state.players.len() {
                if opp_idx == bot_idx {
                    continue;
                }
                let active_bonus = if state.statuses[opp_idx] != PlayerRoundStatus::Busted {
                    10
                } else {
                    -20
                };
                let leader_bonus = projected_total(state, opp_idx) / 15;
                for (c_idx, &card) in state.lines[opp_idx].iter().enumerate() {
                    let harm = match card {
                        VengeanceCard::Lucky13 => 28,
                        VengeanceCard::Number { value } => i32::from(value) + 4,
                        VengeanceCard::Unlucky7 => 8,
                        VengeanceCard::SpecialZero => -18,
                        VengeanceCard::Div2 | VengeanceCard::Minus { .. } => -25,
                        _ => 0,
                    } + active_bonus
                        + leader_bonus;
                    if best.is_none_or(|b| harm > b.0) {
                        best = Some((harm, opp_idx, c_idx));
                    }
                }
            }
            let (_, t_idx, c_idx) = best?;
            Some(VengeanceAction::ResolveDiscard {
                target_player: state.players[t_idx].id.clone(),
                card_idx: c_idx,
            })
        }
        PendingTask::ResolveFlip7Bonus { winner_idx } => {
            if winner_idx != bot_idx {
                return None;
            }
            let leader = (0..state.players.len())
                .filter(|&i| i != bot_idx)
                .max_by_key(|&i| (projected_total(state, i), rng.random_range(0..100)));
            let subtract_target = leader.and_then(|l_idx| {
                let l_total = projected_total(state, l_idx);
                let my_total = state.total_scores[bot_idx]
                    + compute_line_score(
                        &state.lines[bot_idx],
                        PlayerRoundStatus::Flip7,
                        &state.rules,
                        0,
                    )
                    .round_delta;
                if l_total >= state.rules.target_score - state.rules.flip7_bonus
                    || l_total >= my_total + state.rules.flip7_bonus * 2
                {
                    Some(state.players[l_idx].id.clone())
                } else {
                    None
                }
            });
            Some(VengeanceAction::ResolveFlip7Bonus { subtract_target })
        }
        PendingTask::InitialDeal { .. } | PendingTask::ForcedDraw { .. } => None,
    }
}

fn projected_total(state: &VengeanceState, idx: usize) -> i32 {
    state.total_scores[idx]
        + compute_line_score(&state.lines[idx], state.statuses[idx], &state.rules, 0).round_delta
}

fn score_card_gain(state: &VengeanceState, player_idx: usize, card: VengeanceCard) -> i32 {
    let line = &state.lines[player_idx];
    let status = state.statuses[player_idx];
    if card == VengeanceCard::Unlucky7 {
        let cur = compute_line_score(line, status, &state.rules, 0).round_delta;
        return if holds_special_zero(line) || cur <= 0 {
            35
        } else {
            -cur + 7
        };
    }
    if let Some(key) = number_key(card) {
        if status != PlayerRoundStatus::Busted && line_contains_key(line, key) {
            // Avoid self-bust!
            return -200;
        }
        if card == VengeanceCard::SpecialZero {
            return -120;
        }
        let uniq_after = unique_number_count(line) + 1;
        let flip7_bonus = if status != PlayerRoundStatus::Busted && uniq_after >= 7 {
            500
        } else {
            0
        };
        return card.numeric_value().unwrap_or(0) * 2 + flip7_bonus;
    }
    match card {
        VengeanceCard::Div2 => -80,
        VengeanceCard::Minus { value } => -i32::from(value) * 4,
        _ => 0,
    }
}

fn evaluate_swap_for(
    state: &VengeanceState,
    player_idx: usize,
    give: VengeanceCard,
    receive: VengeanceCard,
) -> i32 {
    let line = &state.lines[player_idx];
    let cur_score =
        compute_line_score(line, state.statuses[player_idx], &state.rules, 0).round_delta;
    let mut simulated = line.clone();
    if let Some(pos) = simulated.iter().position(|&c| c == give) {
        simulated.remove(pos);
    }
    if receive == VengeanceCard::Unlucky7 {
        simulated = vec![VengeanceCard::Unlucky7];
        return compute_line_score(&simulated, state.statuses[player_idx], &state.rules, 0)
            .round_delta
            - cur_score;
    }
    if state.statuses[player_idx] != PlayerRoundStatus::Busted
        && let Some(key) = number_key(receive)
        && line_contains_key(&simulated, key)
    {
        return -cur_score - 50;
    }
    simulated.push(receive);
    let new_score =
        compute_line_score(&simulated, state.statuses[player_idx], &state.rules, 0).round_delta;
    let flip7_bonus = if state.statuses[player_idx] != PlayerRoundStatus::Busted
        && unique_number_count(&simulated) >= 7
    {
        40
    } else {
        0
    };
    let zero_penalty = if holds_special_zero(&simulated) && !holds_special_zero(line) {
        -30
    } else if holds_special_zero(line) && !holds_special_zero(&simulated) {
        30
    } else {
        0
    };
    (new_score - cur_score) + flip7_bonus + zero_penalty
}

/// Estimates bust probability strictly from public cards in `discard` and face-up `lines`
/// subtracted from the known 108-card deck composition.
fn estimate_bust_probability(state: &VengeanceState, bot_idx: usize) -> f32 {
    let mut remaining_counts: BTreeMap<VengeanceCard, usize> = BTreeMap::new();
    for card in build_standard_deck() {
        *remaining_counts.entry(card).or_insert(0) += 1;
    }
    for &card in &state.discard {
        if let Some(c) = remaining_counts.get_mut(&card) {
            *c = c.saturating_sub(1);
        }
    }
    for line in &state.lines {
        for &card in line {
            if let Some(c) = remaining_counts.get_mut(&card) {
                *c = c.saturating_sub(1);
            }
        }
    }

    let total_unseen: usize = remaining_counts.values().sum();
    if total_unseen == 0 {
        return 0.0;
    }

    let line = &state.lines[bot_idx];
    let mut danger = 0usize;
    for (&card, &count) in &remaining_counts {
        if card == VengeanceCard::Unlucky7 {
            // Unlucky 7 wipes instead of busting when drawn!
            continue;
        }
        if let Some(key) = number_key(card)
            && line_contains_key(line, key)
        {
            danger += count;
        }
    }
    danger as f32 / total_unseen as f32
}
