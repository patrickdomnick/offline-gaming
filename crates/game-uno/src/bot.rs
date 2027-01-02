use crate::engine::{UnoGame, UnoState};
use crate::types::{UnoAction, UnoCardKind, UnoCardView, UnoColor, UnoPhase, UnoPlayerView};
use platform_core::{GameModule, PlayerId};
use rand::RngExt;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

/// Chooses the next legal action for `bot_id` strictly from its privacy-safe [`UnoPlayerView`].
pub fn bot_decide(state: &mut UnoState, bot_id: &PlayerId, rng_seed: u64) -> Option<UnoAction> {
    let view = UnoGame.project_for_player(state, Some(bot_id));
    if view.phase != UnoPhase::Playing {
        return None;
    }
    let mut rng = ChaCha8Rng::seed_from_u64(rng_seed);

    // Opportunistically catch any opponent who forgot to call UNO.
    if let Some(target) = view.catchable_player_ids.first() {
        return Some(UnoAction::CatchUno {
            target_player: target.clone(),
        });
    }

    // Always protect our own 1-card hand immediately if needed.
    if view.can_call_uno && view.viewer_hand.len() == 1 {
        return Some(UnoAction::CallUno);
    }

    // Out-of-turn Jump-In when enabled and eligible.
    if &view.active_player_id != bot_id {
        if !view.jump_in_indices.is_empty() && (view.viewer_hand.len() <= 2 || rng.random_bool(0.5))
        {
            return Some(UnoAction::JumpIn {
                card_index: view.jump_in_indices[0],
            });
        }
        return None;
    }

    // Active turn: play best card if one is legal, otherwise pass after draw or draw.
    if !view.playable_indices.is_empty() {
        let card_index = select_best_card(&view, bot_id, &mut rng);
        let card = &view.viewer_hand[card_index];
        let chosen_color = card
            .kind
            .is_wild()
            .then(|| pick_best_color(&view.viewer_hand, card_index, &mut rng));
        let swap_target = if view.rules.seven_zero_swap
            && card.kind == UnoCardKind::Number(7)
            && view.viewer_hand.len() > 1
        {
            pick_best_swap_target(&view, bot_id)
        } else {
            None
        };
        let call_uno = view.viewer_hand.len() == 2;
        return Some(UnoAction::PlayCard {
            card_index,
            chosen_color,
            swap_target,
            call_uno,
        });
    }

    if view.can_pass_after_draw {
        return Some(UnoAction::PassAfterDraw);
    }

    Some(UnoAction::DrawCard)
}

fn select_best_card(view: &UnoPlayerView, bot_id: &PlayerId, rng: &mut ChaCha8Rng) -> usize {
    let min_opp_cards = view
        .players
        .iter()
        .filter(|p| &p.id != bot_id)
        .map(|p| p.hand_count)
        .min()
        .unwrap_or(7);

    let mut color_counts = [0usize; 4];
    for c in &view.viewer_hand {
        if let Some(color) = c.color {
            color_counts[color_idx(color)] += 1;
        }
    }

    let mut best_idx = view.playable_indices[0];
    let mut best_score = i32::MIN;

    for &idx in &view.playable_indices {
        let card = &view.viewer_hand[idx];
        let mut score = if view.pending_draw > 0 {
            // Save Wild Draw Four when a matching Draw Two can stack cleanly.
            match card.kind {
                UnoCardKind::DrawTwo => 100,
                UnoCardKind::WildDrawFour => 50,
                _ => 0,
            }
        } else {
            let mut s = match card.kind {
                UnoCardKind::Number(n) => 40 + i32::from(n),
                UnoCardKind::Skip | UnoCardKind::Reverse => {
                    if min_opp_cards <= 2 {
                        85
                    } else {
                        55
                    }
                }
                UnoCardKind::DrawTwo => {
                    if min_opp_cards <= 2 {
                        95
                    } else {
                        60
                    }
                }
                UnoCardKind::Wild => 15,
                UnoCardKind::WildDrawFour => {
                    if min_opp_cards <= 2 {
                        75
                    } else {
                        10
                    }
                }
            };

            if let Some(color) = card.color {
                s += (color_counts[color_idx(color)] as i32) * 3;
            }

            if view.rules.seven_zero_swap {
                if card.kind == UnoCardKind::Number(7) && view.viewer_hand.len() > 1 {
                    let advantage = view.viewer_hand.len() as i32 - min_opp_cards as i32;
                    s += advantage * 20;
                } else if card.kind == UnoCardKind::Number(0) && view.viewer_hand.len() <= 2 {
                    s -= 30;
                }
            }

            s
        };

        // Tiny deterministic jitter to diversify otherwise tied choices.
        score += rng.random_range(0..=2);

        if score > best_score {
            best_score = score;
            best_idx = idx;
        }
    }

    best_idx
}

fn pick_best_color(hand: &[UnoCardView], excluding_idx: usize, rng: &mut ChaCha8Rng) -> UnoColor {
    let mut counts = [0usize; 4];
    for (i, card) in hand.iter().enumerate() {
        if i == excluding_idx {
            continue;
        }
        if let Some(color) = card.color {
            counts[color_idx(color)] += 1;
        }
    }
    let max_count = counts.iter().copied().max().unwrap_or(0);
    let tied: Vec<UnoColor> = UnoColor::ALL
        .into_iter()
        .filter(|&c| counts[color_idx(c)] == max_count)
        .collect();
    tied[rng.random_range(0..tied.len())]
}

fn pick_best_swap_target(view: &UnoPlayerView, bot_id: &PlayerId) -> Option<PlayerId> {
    view.players
        .iter()
        .filter(|p| &p.id != bot_id)
        .min_by_key(|p| p.hand_count)
        .map(|p| p.id.clone())
}

const fn color_idx(color: UnoColor) -> usize {
    match color {
        UnoColor::Red => 0,
        UnoColor::Yellow => 1,
        UnoColor::Green => 2,
        UnoColor::Blue => 3,
    }
}
