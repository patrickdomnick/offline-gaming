use crate::engine::{GridSlot, SkyjoState};
use crate::types::{GRID_COLS, GRID_SIZE, SkyjoAction, SkyjoPhase, TurnStage};
use platform_core::PlayerId;
use rand::RngExt;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

/// Strictly honest snapshot of a bot's own grid and public table state.
/// Never reads hidden card values or draw deck ordering.
struct BotObservation {
    own_slots: [Option<VisibleState>; GRID_SIZE],
    discard_top: Option<i8>,
    drawn_card: Option<i8>,
    turn_stage: TurnStage,
    column_clear_enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisibleState {
    FaceUp(i8),
    Cleared,
}

impl BotObservation {
    fn from_state(state: &SkyjoState, bot_idx: usize) -> Self {
        let mut own_slots = [None; GRID_SIZE];
        for (i, slot) in state.grids[bot_idx].iter().enumerate() {
            own_slots[i] = match *slot {
                GridSlot::Hidden(_) => None,
                GridSlot::FaceUp(v) => Some(VisibleState::FaceUp(v)),
                GridSlot::Cleared => Some(VisibleState::Cleared),
            };
        }

        Self {
            own_slots,
            discard_top: state.discard.last().copied(),
            drawn_card: state.drawn_card,
            turn_stage: state.turn_stage,
            column_clear_enabled: state.rules.column_clear_enabled,
        }
    }

    fn column_indices(col: usize) -> [usize; 3] {
        [col, col + GRID_COLS, col + GRID_COLS * 2]
    }

    fn hidden_slots(&self) -> Vec<usize> {
        self.own_slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.is_none().then_some(i))
            .collect()
    }

    fn face_up_slots(&self) -> Vec<(usize, i8)> {
        self.own_slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| match s {
                Some(VisibleState::FaceUp(v)) => Some((i, *v)),
                _ => None,
            })
            .collect()
    }

    fn non_cleared_slots(&self) -> Vec<usize> {
        self.own_slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| (!matches!(s, Some(VisibleState::Cleared))).then_some(i))
            .collect()
    }

    /// Returns a slot index whose replacement by `value` immediately clears a 3-card column.
    fn triple_completion_slot(&self, value: i8) -> Option<usize> {
        if !self.column_clear_enabled {
            return None;
        }
        let mut best: Option<(i32, usize)> = None;
        for col in 0..GRID_COLS {
            let idxs = Self::column_indices(col);
            let mut matching = 0usize;
            let mut target = None;
            let mut target_score = 0i32;
            for idx in idxs {
                match self.own_slots[idx] {
                    Some(VisibleState::FaceUp(v)) if v == value => matching += 1,
                    Some(VisibleState::FaceUp(v)) => {
                        target = Some(idx);
                        target_score = i32::from(v) + 20;
                    }
                    None => {
                        target = Some(idx);
                        target_score = 10;
                    }
                    Some(VisibleState::Cleared) => {}
                }
            }
            if matching == 2
                && let Some(t) = target
            {
                let score = i32::from(value) * 3 + target_score;
                if best.is_none_or(|(b, _)| score > b) {
                    best = Some((score, t));
                }
            }
        }
        best.map(|(_, idx)| idx)
    }

    /// Returns `true` if `slot` belongs to a 2-card face-up matching column pair.
    fn is_protected_pair_slot(&self, slot: usize) -> bool {
        if !self.column_clear_enabled {
            return false;
        }
        let Some(Some(VisibleState::FaceUp(val))) = self.own_slots.get(slot).copied() else {
            return false;
        };
        let col = slot % GRID_COLS;
        let matching_in_col = Self::column_indices(col)
            .into_iter()
            .filter(|&idx| matches!(self.own_slots[idx], Some(VisibleState::FaceUp(v)) if v == val))
            .count();
        matching_in_col >= 2
    }

    /// Finds a column that already has 1 face-up `value` (and no conflicting pair) and returns
    /// the best non-matching slot in that column to turn it into a matching pair.
    fn pair_building_slot(&self, value: i8) -> Option<usize> {
        if !self.column_clear_enabled {
            return None;
        }
        let mut best_face_up: Option<(i8, usize)> = None;
        let mut best_hidden: Option<usize> = None;

        for col in 0..GRID_COLS {
            let idxs = Self::column_indices(col);
            let matching = idxs
                .iter()
                .filter(
                    |&&i| matches!(self.own_slots[i], Some(VisibleState::FaceUp(v)) if v == value),
                )
                .count();
            if matching != 1 {
                continue;
            }
            for idx in idxs {
                match self.own_slots[idx] {
                    Some(VisibleState::FaceUp(v)) if v != value && v > value => {
                        if best_face_up.is_none_or(|(bv, _)| v > bv) {
                            best_face_up = Some((v, idx));
                        }
                    }
                    None if best_hidden.is_none() => best_hidden = Some(idx),
                    _ => {}
                }
            }
        }

        best_face_up.map(|(_, i)| i).or(best_hidden)
    }

    /// Picks the highest-value face-up slot (skipping protected pair slots when `skip_pairs` is true).
    fn highest_face_up(&self, skip_pairs: bool) -> Option<(usize, i8)> {
        self.face_up_slots()
            .into_iter()
            .filter(|&(i, _)| !skip_pairs || !self.is_protected_pair_slot(i))
            .max_by_key(|&(i, v)| (v, std::cmp::Reverse(i)))
    }

    /// Picks a hidden slot, preferring columns that already have a pair (hunting for a triple).
    fn preferred_hidden_for_flip(&self, rng: &mut ChaCha8Rng) -> Option<usize> {
        let hidden = self.hidden_slots();
        if hidden.is_empty() {
            return None;
        }
        if self.column_clear_enabled {
            let pair_targets: Vec<usize> = hidden
                .iter()
                .copied()
                .filter(|&slot| {
                    let col = slot % GRID_COLS;
                    let mut vals = Vec::new();
                    for idx in Self::column_indices(col) {
                        if let Some(VisibleState::FaceUp(v)) = self.own_slots[idx] {
                            vals.push(v);
                        }
                    }
                    vals.len() == 2 && vals[0] == vals[1]
                })
                .collect();
            if !pair_targets.is_empty() {
                return Some(pair_targets[rng.random_range(0..pair_targets.len())]);
            }
        }
        Some(hidden[rng.random_range(0..hidden.len())])
    }

    /// Picks a hidden slot for placing a kept card, avoiding columns that already have a pair.
    fn preferred_hidden_for_swap(&self, value: i8, rng: &mut ChaCha8Rng) -> Option<usize> {
        let hidden = self.hidden_slots();
        if hidden.is_empty() {
            return None;
        }
        if self.column_clear_enabled {
            // Prefer matching a single card in the same column to build a pair.
            if let Some(slot) = self.pair_building_slot(value)
                && self.own_slots[slot].is_none()
            {
                return Some(slot);
            }
            // Otherwise avoid overwriting the hidden slot of an existing different pair.
            let non_pair_hidden: Vec<usize> = hidden
                .iter()
                .copied()
                .filter(|&slot| {
                    let col = slot % GRID_COLS;
                    let vals: Vec<i8> = Self::column_indices(col)
                        .into_iter()
                        .filter_map(|idx| match self.own_slots[idx] {
                            Some(VisibleState::FaceUp(v)) => Some(v),
                            _ => None,
                        })
                        .collect();
                    !(vals.len() == 2 && vals[0] == vals[1])
                })
                .collect();
            if !non_pair_hidden.is_empty() {
                return Some(non_pair_hidden[rng.random_range(0..non_pair_hidden.len())]);
            }
        }
        Some(hidden[rng.random_range(0..hidden.len())])
    }
}

/// Chooses the next legal action for `bot_id` using only publicly visible grid information.
pub fn bot_decide(state: &mut SkyjoState, bot_id: &PlayerId, rng_seed: u64) -> Option<SkyjoAction> {
    let bot_idx = state.players.iter().position(|p| &p.id == bot_id)?;
    let mut rng = ChaCha8Rng::seed_from_u64(rng_seed);

    match state.phase {
        SkyjoPhase::InitialReveal => {
            if state.initial_revealed_count[bot_idx] >= 2 {
                return None;
            }
            let hidden: Vec<usize> = state.grids[bot_idx]
                .iter()
                .enumerate()
                .filter_map(|(i, slot)| slot.is_hidden().then_some(i))
                .collect();
            if hidden.is_empty() {
                return None;
            }
            // Prefer revealing cards in distinct columns first.
            let distinct_col: Vec<usize> = hidden
                .iter()
                .copied()
                .filter(|&slot| {
                    let col = slot % GRID_COLS;
                    let has_revealed = [col, col + GRID_COLS, col + GRID_COLS * 2]
                        .into_iter()
                        .any(|idx| state.grids[bot_idx][idx].is_face_up());
                    !has_revealed
                })
                .collect();
            let pool = if distinct_col.is_empty() {
                &hidden
            } else {
                &distinct_col
            };
            let pick = pool[rng.random_range(0..pool.len())];
            Some(SkyjoAction::RevealInitial { slot_index: pick })
        }
        SkyjoPhase::Playing => {
            if state.active_player_idx != bot_idx {
                return None;
            }
            let obs = BotObservation::from_state(state, bot_idx);
            Some(decide_playing(&obs, &mut rng))
        }
        SkyjoPhase::RoundEnd | SkyjoPhase::GameOver => None,
    }
}

fn decide_playing(obs: &BotObservation, rng: &mut ChaCha8Rng) -> SkyjoAction {
    match obs.turn_stage {
        TurnStage::ChooseAction => {
            if let Some(top) = obs.discard_top {
                if obs.triple_completion_slot(top).is_some() {
                    return SkyjoAction::TakeDiscard;
                }
                if top <= 3 {
                    return SkyjoAction::TakeDiscard;
                }
                if top <= 5 && obs.pair_building_slot(top).is_some() {
                    return SkyjoAction::TakeDiscard;
                }
            }
            SkyjoAction::DrawDeck
        }
        TurnStage::DecideDrawnCard => {
            let Some(drawn) = obs.drawn_card else {
                return fallback_action(obs);
            };

            if let Some(slot) = obs.triple_completion_slot(drawn) {
                return SkyjoAction::SwapGrid { slot_index: slot };
            }

            // Replace a high non-protected face-up card if it is a strong improvement.
            if let Some((slot, val)) = obs.highest_face_up(true)
                && val > drawn
                && (drawn <= 4 || val - drawn >= 3)
            {
                return SkyjoAction::SwapGrid { slot_index: slot };
            }

            // Low drawn cards are also great for building pairs or replacing unknown cards.
            if drawn <= 3
                && let Some(slot) = obs.preferred_hidden_for_swap(drawn, rng)
            {
                return SkyjoAction::SwapGrid { slot_index: slot };
            }

            // Break a high pair only if the drawn card is very low (0 or negative) or no hidden remain.
            if let Some((slot, val)) = obs.highest_face_up(false)
                && val > drawn
                && (drawn <= 0 || obs.hidden_slots().is_empty())
            {
                return SkyjoAction::SwapGrid { slot_index: slot };
            }

            // Prefer flipping a hidden slot when discarding the drawn card.
            if let Some(slot) = obs.preferred_hidden_for_flip(rng) {
                return SkyjoAction::DiscardAndFlip { slot_index: slot };
            }

            fallback_action(obs)
        }
        TurnStage::PlaceDiscardCard => {
            let drawn = obs.drawn_card.unwrap_or(12);

            if let Some(slot) = obs.triple_completion_slot(drawn) {
                return SkyjoAction::SwapGrid { slot_index: slot };
            }

            if drawn <= 5
                && let Some(slot) = obs.pair_building_slot(drawn)
            {
                return SkyjoAction::SwapGrid { slot_index: slot };
            }

            if let Some((slot, val)) = obs.highest_face_up(true)
                && (val > drawn || obs.hidden_slots().is_empty())
            {
                return SkyjoAction::SwapGrid { slot_index: slot };
            }

            if let Some(slot) = obs.preferred_hidden_for_swap(drawn, rng) {
                return SkyjoAction::SwapGrid { slot_index: slot };
            }

            if let Some((slot, _)) = obs.highest_face_up(false) {
                return SkyjoAction::SwapGrid { slot_index: slot };
            }

            let slot = obs.non_cleared_slots().into_iter().next().unwrap_or(0);
            SkyjoAction::SwapGrid { slot_index: slot }
        }
    }
}

fn fallback_action(obs: &BotObservation) -> SkyjoAction {
    if let Some((slot, _)) = obs.highest_face_up(false) {
        return SkyjoAction::SwapGrid { slot_index: slot };
    }
    let slot = obs.non_cleared_slots().into_iter().next().unwrap_or(0);
    SkyjoAction::SwapGrid { slot_index: slot }
}
