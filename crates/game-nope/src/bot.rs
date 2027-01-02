use crate::engine::{NopeState, can_draw_from_piles, current_requirement};
use crate::types::{ActiveRequirement, NopeAction, NopeCard, NopeCardKind, NopeColor, NopePhase};
use platform_core::PlayerId;
use rand::RngExt;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

/// Chooses the next legal action for `bot_id` using only information visible to that seat.
///
/// Strategy follows official NOPE! wisdom:
/// - Preserve single-color number cards by preferring dual-color cards in valid sets.
/// - Save action cards for emergencies, self-elimination saves, or low-hand `Nominate` attacks.
/// - Draw when stuck before saying `NOPE!`; never produces illegal actions or loops.
pub fn bot_decide(state: &mut NopeState, bot_id: &PlayerId, rng_seed: u64) -> Option<NopeAction> {
    if state.phase != NopePhase::Playing {
        return None;
    }
    let bot_idx = state.players.iter().position(|p| &p.id == bot_id)?;
    if state.eliminated[bot_idx] || state.active_player_idx != bot_idx {
        return None;
    }

    let hand = &state.hands[bot_idx];
    if hand.is_empty() {
        return None;
    }

    let req = current_requirement(state);
    let mut rng = ChaCha8Rng::seed_from_u64(rng_seed);

    let other_active: Vec<(PlayerId, usize)> = state
        .players
        .iter()
        .enumerate()
        .filter(|(idx, _)| *idx != bot_idx && !state.eliminated[*idx])
        .map(|(idx, p)| (p.id.clone(), hand_len(state, idx)))
        .collect();

    let best_set = choose_best_set(hand, &req);
    let action_indices = valid_action_indices(hand, &req, !other_active.is_empty());

    // Tactical Nominate when holding plenty of cards and an opponent is close to elimination.
    let nominate_idx = action_indices
        .iter()
        .copied()
        .find(|&idx| matches!(hand[idx].kind, NopeCardKind::Nominate));
    let vulnerable_target_exists = other_active.iter().any(|(_, c)| *c <= 2);
    if hand.len() >= 4
        && vulnerable_target_exists
        && let Some(idx) = nominate_idx
        && rng.random_bool(0.55)
    {
        return Some(build_nominate_action(idx, hand, &other_active, &mut rng));
    }

    // If playing a set would immediately eliminate us (hand.len() == set.len()),
    // prefer a 1-card action to stay alive for another turn.
    if let Some(ref set) = best_set {
        let would_eliminate_self = set.len() >= hand.len();
        if would_eliminate_self && hand.len() > 1 && !action_indices.is_empty() {
            return Some(choose_best_action(
                hand,
                &action_indices,
                &other_active,
                &mut rng,
            ));
        }
        return Some(NopeAction::PlaySet {
            card_indices: set.clone(),
        });
    }

    if !action_indices.is_empty() {
        return Some(choose_best_action(
            hand,
            &action_indices,
            &other_active,
            &mut rng,
        ));
    }

    if !state.drew_this_turn && can_draw_from_piles(state) {
        Some(NopeAction::DrawCard)
    } else {
        Some(NopeAction::SayNope)
    }
}

fn hand_len(state: &NopeState, idx: usize) -> usize {
    state.hands[idx].len()
}

fn valid_action_indices(
    hand: &[NopeCard],
    req: &ActiveRequirement,
    has_other_active: bool,
) -> Vec<usize> {
    hand.iter()
        .enumerate()
        .filter_map(|(idx, card)| {
            let ok = match card.kind {
                NopeCardKind::Reset => true,
                NopeCardKind::Nominate => has_other_active,
                NopeCardKind::Invisible { color } => req.any_single || req.colors.contains(&color),
                NopeCardKind::Single { .. } | NopeCardKind::Dual { .. } => false,
            };
            ok.then_some(idx)
        })
        .collect()
}

/// Chooses the best legal `PlaySet` in `O(n log n)` per required color, prioritizing:
/// 1. Avoiding `Invisible` cards in sets (saving them as emergency dodges).
/// 2. Spending `Dual` cards before `Single` cards to keep single-color cards in hand.
/// 3. Placing the top card that best aligns with remaining hand colors and applies safe pressure.
fn choose_best_set(hand: &[NopeCard], req: &ActiveRequirement) -> Option<Vec<usize>> {
    if req.any_single {
        let mut candidates: Vec<(u8, u8, usize)> = hand
            .iter()
            .enumerate()
            .filter_map(|(idx, card)| {
                let (kind_rank, top_pref) = match card.kind {
                    NopeCardKind::Dual {
                        color_a,
                        color_b,
                        count,
                    } => {
                        let coverage = count_hand_color(hand, color_a, Some(idx))
                            + count_hand_color(hand, color_b, Some(idx));
                        (0, pressure_score(count, coverage))
                    }
                    NopeCardKind::Single { color, count } => {
                        let coverage = count_hand_color(hand, color, Some(idx));
                        (1, pressure_score(count, coverage))
                    }
                    NopeCardKind::Reset
                    | NopeCardKind::Invisible { .. }
                    | NopeCardKind::Nominate => {
                        return None;
                    }
                };
                Some((kind_rank, top_pref, idx))
            })
            .collect();
        candidates.sort_by_key(|&(kind_rank, top_pref, idx)| (kind_rank, top_pref, idx));
        return candidates.first().map(|&(_, _, idx)| vec![idx]);
    }

    let needed = req.count as usize;
    if needed == 0 {
        return None;
    }

    type SetScore = (usize, usize, usize, u8);
    let mut best_choice: Option<(SetScore, Vec<usize>)> = None;

    for &req_color in &req.colors {
        let mut matching: Vec<(u8, usize)> = hand
            .iter()
            .enumerate()
            .filter_map(|(idx, card)| {
                if !card.matches_color(req_color) {
                    return None;
                }
                // Lower rank = spend first. Dual before Single before Invisible.
                let spend_rank = match card.kind {
                    NopeCardKind::Dual { .. } => 0,
                    NopeCardKind::Single { .. } => 1,
                    NopeCardKind::Invisible { .. } => 2,
                    NopeCardKind::Reset | NopeCardKind::Nominate => 3,
                };
                Some((spend_rank, idx))
            })
            .collect();

        if matching.len() < needed {
            continue;
        }

        matching.sort_by_key(|&(rank, idx)| (rank, idx));
        let mut picked: Vec<usize> = matching
            .into_iter()
            .take(needed)
            .map(|(_, idx)| idx)
            .collect();

        // Pick which card in `picked` should be played last (becomes new top card).
        // Avoid placing Invisible on top unless all picked cards are Invisible.
        let best_top_pos = (0..picked.len())
            .min_by_key(|&pos| {
                let card = &hand[picked[pos]];
                top_card_penalty(card, hand, &picked)
            })
            .unwrap_or(picked.len() - 1);
        let last_pos = picked.len() - 1;
        picked.swap(best_top_pos, last_pos);

        let invis_used = picked
            .iter()
            .filter(|&&i| matches!(hand[i].kind, NopeCardKind::Invisible { .. }))
            .count();
        let single_used = picked
            .iter()
            .filter(|&&i| hand[i].is_single_color_number())
            .count();
        let top_penalty = top_card_penalty(&hand[picked[last_pos]], hand, &picked);
        let key = (invis_used, single_used, top_penalty.0, top_penalty.1);

        if best_choice
            .as_ref()
            .is_none_or(|(best_key, _)| key < *best_key)
        {
            best_choice = Some((key, picked));
        }
    }

    best_choice.map(|(_, set)| set)
}

fn count_hand_color(hand: &[NopeCard], color: NopeColor, exclude: Option<usize>) -> usize {
    hand.iter()
        .enumerate()
        .filter(|(idx, card)| Some(*idx) != exclude && card.matches_color(color))
        .count()
}

fn pressure_score(count: u8, coverage: usize) -> u8 {
    // Lower score is better: prefer cards with higher coverage and modest count when low.
    let cov_penalty = 20u8.saturating_sub(coverage.min(20) as u8);
    let count_penalty = match count {
        2 => 0,
        3 => 1,
        _ => 2,
    };
    cov_penalty.saturating_add(count_penalty)
}

fn top_card_penalty(card: &NopeCard, hand: &[NopeCard], picked: &[usize]) -> (usize, u8) {
    match card.kind {
        NopeCardKind::Invisible { .. } => (2, 255),
        NopeCardKind::Single { color, count } => {
            let remaining = hand
                .iter()
                .enumerate()
                .filter(|(idx, c)| !picked.contains(idx) && c.matches_color(color))
                .count();
            let lacking = usize::from(count).saturating_sub(remaining);
            let tie = if count == 2 {
                0
            } else if count == 3 {
                1
            } else {
                2
            };
            (usize::from(lacking > 0), tie)
        }
        NopeCardKind::Dual {
            color_a,
            color_b,
            count,
        } => {
            let remaining = hand
                .iter()
                .enumerate()
                .filter(|(idx, c)| {
                    !picked.contains(idx) && (c.matches_color(color_a) || c.matches_color(color_b))
                })
                .count();
            let lacking = usize::from(count).saturating_sub(remaining);
            let tie = if count == 2 {
                0
            } else if count == 3 {
                1
            } else {
                2
            };
            (usize::from(lacking > 0), tie)
        }
        NopeCardKind::Reset | NopeCardKind::Nominate => (3, 255),
    }
}

fn choose_best_action(
    hand: &[NopeCard],
    action_indices: &[usize],
    other_active: &[(PlayerId, usize)],
    rng: &mut ChaCha8Rng,
) -> NopeAction {
    // Prefer Invisible (narrower usability) -> Nominate (offensive) -> Reset (universal escape).
    if let Some(&idx) = action_indices
        .iter()
        .find(|&&i| matches!(hand[i].kind, NopeCardKind::Invisible { .. }))
    {
        return NopeAction::PlayAction {
            card_index: idx,
            nominate_target: None,
            nominate_color: None,
            nominate_count: None,
        };
    }

    if !other_active.is_empty()
        && let Some(&idx) = action_indices
            .iter()
            .find(|&&i| matches!(hand[i].kind, NopeCardKind::Nominate))
    {
        return build_nominate_action(idx, hand, other_active, rng);
    }

    let idx = action_indices[0];
    NopeAction::PlayAction {
        card_index: idx,
        nominate_target: None,
        nominate_color: None,
        nominate_count: None,
    }
}

fn build_nominate_action(
    card_index: usize,
    hand: &[NopeCard],
    other_active: &[(PlayerId, usize)],
    rng: &mut ChaCha8Rng,
) -> NopeAction {
    let min_cards = other_active.iter().map(|(_, c)| *c).min().unwrap_or(0);
    let tied_targets: Vec<&PlayerId> = other_active
        .iter()
        .filter(|(_, c)| *c == min_cards)
        .map(|(id, _)| id)
        .collect();
    let target = tied_targets[rng.random_range(0..tied_targets.len())].clone();

    // Pick a color the bot holds plentifully in case play cycles back around.
    let color_counts: Vec<(usize, NopeColor)> = NopeColor::ALL
        .into_iter()
        .map(|color| {
            let cnt = hand
                .iter()
                .enumerate()
                .filter(|(i, c)| *i != card_index && c.matches_color(color))
                .count();
            (cnt, color)
        })
        .collect();
    let max_cnt = color_counts.iter().map(|(cnt, _)| *cnt).max().unwrap_or(0);
    let best_colors: Vec<NopeColor> = color_counts
        .into_iter()
        .filter(|(cnt, _)| *cnt == max_cnt)
        .map(|(_, color)| color)
        .collect();
    let nominate_color = best_colors[rng.random_range(0..best_colors.len())];

    let nominate_count = if min_cards <= 3 {
        3
    } else {
        rng.random_range(2..=3)
    };

    NopeAction::PlayAction {
        card_index,
        nominate_target: Some(target),
        nominate_color: Some(nominate_color),
        nominate_count: Some(nominate_count),
    }
}
