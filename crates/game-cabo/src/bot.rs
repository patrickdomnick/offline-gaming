use crate::engine::CaboState;
use crate::types::{CaboAction, CaboPhase, CardAbility, TurnStage, card_ability};
use platform_core::PlayerId;
use rand::RngExt;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use std::collections::BTreeMap;

/// Strictly honest imperfect memory tracked per seat for bot decision-making.
#[derive(Debug, Clone, Default)]
pub struct BotMemory {
    pub known_own: BTreeMap<usize, u8>,
    pub known_other: BTreeMap<(PlayerId, usize), u8>,
}

impl BotMemory {
    pub fn remember_own(&mut self, slot: usize, value: u8) {
        self.known_own.insert(slot, value);
    }

    pub fn forget_own(&mut self, slot: usize) {
        self.known_own.remove(&slot);
    }

    pub fn remember_other(&mut self, owner: PlayerId, slot: usize, value: u8) {
        self.known_other.insert((owner, slot), value);
    }

    pub fn forget_other(&mut self, owner: &PlayerId, slot: usize) {
        self.known_other.remove(&(owner.clone(), slot));
    }

    pub fn clear(&mut self) {
        self.known_own.clear();
        self.known_other.clear();
    }

    /// Remaps known slot indices after `owner` completes a matching multi- or single-card exchange.
    pub fn remap_after_match_exchange(
        &mut self,
        owner: &PlayerId,
        is_self: bool,
        removed_sorted: &[usize],
        insert_at: usize,
        new_value_known: Option<u8>,
    ) {
        if is_self {
            let old = std::mem::take(&mut self.known_own);
            for (old_idx, val) in old {
                if removed_sorted.binary_search(&old_idx).is_ok() {
                    continue;
                }
                let new_idx = remap_surviving_slot(old_idx, removed_sorted, insert_at);
                self.known_own.insert(new_idx, val);
            }
            if let Some(val) = new_value_known {
                self.known_own.insert(insert_at, val);
            } else {
                self.known_own.remove(&insert_at);
            }
        } else {
            let old = std::mem::take(&mut self.known_other);
            for ((player, old_idx), val) in old {
                if &player != owner {
                    self.known_other.insert((player, old_idx), val);
                    continue;
                }
                if removed_sorted.binary_search(&old_idx).is_ok() {
                    continue;
                }
                let new_idx = remap_surviving_slot(old_idx, removed_sorted, insert_at);
                self.known_other.insert((player, new_idx), val);
            }
            if let Some(val) = new_value_known {
                self.known_other.insert((owner.clone(), insert_at), val);
            } else {
                self.known_other.remove(&(owner.clone(), insert_at));
            }
        }
    }

    /// Actor swaps its own remembered values between its slot and the target slot.
    pub fn apply_swap_as_actor(&mut self, target: &PlayerId, own_slot: usize, target_slot: usize) {
        let old_own = self.known_own.remove(&own_slot);
        let old_target = self.known_other.remove(&(target.clone(), target_slot));
        if let Some(val) = old_target {
            self.known_own.insert(own_slot, val);
        }
        if let Some(val) = old_own {
            self.known_other.insert((target.clone(), target_slot), val);
        }
    }

    /// Observer forgets both swapped slots (unless a card is publicly face-up, handled separately).
    pub fn forget_swapped_as_observer(
        &mut self,
        self_id: &PlayerId,
        a: &PlayerId,
        a_slot: usize,
        b: &PlayerId,
        b_slot: usize,
    ) {
        for (owner, slot) in [(a, a_slot), (b, b_slot)] {
            if owner == self_id {
                self.forget_own(slot);
            } else {
                self.forget_other(owner, slot);
            }
        }
    }
}

fn remap_surviving_slot(old_idx: usize, removed_sorted: &[usize], insert_at: usize) -> usize {
    let removed_before = removed_sorted.iter().take_while(|&&r| r < old_idx).count();
    let shifted = old_idx - removed_before;
    if old_idx > insert_at {
        shifted + 1
    } else {
        shifted
    }
}

/// Purely visible view constructed strictly from public face-up cards and `BotMemory`.
struct BotObservation {
    own_slots: Vec<Option<u8>>,
    other_players: Vec<(PlayerId, Vec<Option<u8>>)>,
    discard_top: Option<u8>,
    cabo_already_called: bool,
    turns_completed: u32,
    drawn_card: Option<u8>,
    turn_stage: TurnStage,
}

impl BotObservation {
    fn from_state(state: &CaboState, bot_idx: usize) -> Self {
        let bot_id = &state.players[bot_idx].id;
        let memory = state.bot_memories.get(bot_id);

        let own_slots = state.hands[bot_idx]
            .iter()
            .enumerate()
            .map(|(slot, card)| {
                if card.face_up {
                    Some(card.value)
                } else {
                    memory.and_then(|m| m.known_own.get(&slot).copied())
                }
            })
            .collect();

        let other_players = state
            .players
            .iter()
            .enumerate()
            .filter(|(idx, _)| *idx != bot_idx)
            .map(|(idx, player)| {
                let slots = state.hands[idx]
                    .iter()
                    .enumerate()
                    .map(|(slot, card)| {
                        if card.face_up {
                            Some(card.value)
                        } else {
                            memory.and_then(|m| {
                                m.known_other.get(&(player.id.clone(), slot)).copied()
                            })
                        }
                    })
                    .collect();
                (player.id.clone(), slots)
            })
            .collect();

        Self {
            own_slots,
            other_players,
            discard_top: state.discard.last().copied(),
            cabo_already_called: state.cabo_caller_idx.is_some(),
            turns_completed: state.turns_completed,
            drawn_card: state.drawn_card,
            turn_stage: state.turn_stage,
        }
    }

    fn estimated_sum(&self) -> (f32, bool) {
        let mut total = 0.0f32;
        let mut all_known = true;
        for slot in &self.own_slots {
            match slot {
                Some(v) => total += *v as f32,
                None => {
                    total += 6.5;
                    all_known = false;
                }
            }
        }
        (total, all_known)
    }

    fn unknown_own_slots(&self) -> Vec<usize> {
        self.own_slots
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.is_none().then_some(i))
            .collect()
    }

    fn highest_known_own(&self) -> Option<(usize, u8)> {
        self.own_slots
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.map(|val| (i, val)))
            .max_by_key(|&(i, val)| (val, std::cmp::Reverse(i)))
    }

    fn best_known_matching_group(&self) -> Option<(u8, Vec<usize>)> {
        let mut groups: BTreeMap<u8, Vec<usize>> = BTreeMap::new();
        for (slot, val) in self.own_slots.iter().enumerate() {
            if let Some(v) = val {
                groups.entry(*v).or_default().push(slot);
            }
        }
        groups
            .into_iter()
            .filter(|(_, slots)| slots.len() >= 2)
            .max_by_key(|(val, slots)| ((*val as usize) * slots.len(), slots.len(), *val))
    }

    fn unknown_other_slots(&self) -> Vec<(PlayerId, usize)> {
        let mut targets = Vec::new();
        for (player_id, slots) in &self.other_players {
            for (slot_idx, val) in slots.iter().enumerate() {
                if val.is_none() {
                    targets.push((player_id.clone(), slot_idx));
                }
            }
        }
        targets
    }

    fn lowest_known_other(&self) -> Option<(PlayerId, usize, u8)> {
        self.other_players
            .iter()
            .flat_map(|(player_id, slots)| {
                slots
                    .iter()
                    .enumerate()
                    .filter_map(|(slot_idx, val)| val.map(|v| (player_id.clone(), slot_idx, v)))
            })
            .min_by_key(|(_, slot_idx, val)| (*val, *slot_idx))
    }

    fn has_useful_ability_target(&self, ability: CardAbility) -> bool {
        match ability {
            CardAbility::PeekOwn => !self.unknown_own_slots().is_empty(),
            CardAbility::SpyOther => !self.unknown_other_slots().is_empty(),
            CardAbility::Swap => {
                if let Some((_, own_val)) = self.highest_known_own() {
                    if let Some((_, _, opp_val)) = self.lowest_known_other()
                        && own_val > opp_val
                    {
                        return true;
                    }
                    if own_val >= 9 && !self.unknown_other_slots().is_empty() {
                        return true;
                    }
                } else if let Some((_, _, opp_val)) = self.lowest_known_other()
                    && opp_val <= 3
                    && !self.own_slots.is_empty()
                {
                    return true;
                }
                false
            }
        }
    }
}

/// Chooses the next legal action for `bot_id` using only publicly visible state and honest memory.
pub fn bot_decide(state: &mut CaboState, bot_id: &PlayerId, rng_seed: u64) -> Option<CaboAction> {
    let bot_idx = state.players.iter().position(|p| &p.id == bot_id)?;
    let mut rng = ChaCha8Rng::seed_from_u64(rng_seed);

    match state.phase {
        CaboPhase::InitialPeek => {
            if state.initial_ready[bot_idx] {
                return None;
            }
            let peeked = &state.initial_peeked_slots[bot_idx];
            let required = state.hands[bot_idx].len().min(2);
            if peeked.len() < required {
                let next_slot =
                    (0..state.hands[bot_idx].len()).find(|slot| !peeked.contains(slot))?;
                return Some(CaboAction::InitialPeek {
                    slot_index: next_slot,
                });
            }
            Some(CaboAction::ConfirmReady)
        }
        CaboPhase::Playing => {
            if state.active_player_idx != bot_idx {
                return None;
            }
            let obs = BotObservation::from_state(state, bot_idx);
            Some(decide_playing(&obs, &mut rng))
        }
        CaboPhase::RoundEnd | CaboPhase::GameOver => None,
    }
}

fn decide_playing(obs: &BotObservation, rng: &mut ChaCha8Rng) -> CaboAction {
    match obs.turn_stage {
        TurnStage::ChooseAction => {
            let (est_sum, all_known) = obs.estimated_sum();
            let should_call_cabo = !obs.cabo_already_called
                && obs.turns_completed >= 2
                && ((all_known && est_sum <= 5.0) || est_sum <= 6.0);
            if should_call_cabo {
                return CaboAction::CallCabo;
            }

            if let Some(top) = obs.discard_top {
                let has_high_known = obs
                    .highest_known_own()
                    .is_some_and(|(_, v)| v >= 6 && v > top);
                let has_unknown = !obs.unknown_own_slots().is_empty();
                let has_high_pair = obs
                    .best_known_matching_group()
                    .is_some_and(|(v, _)| v >= 6 && top <= 5);
                if (top <= 3 && (has_high_known || has_unknown)) || has_high_pair {
                    return CaboAction::DrawDiscard;
                }
            }

            CaboAction::DrawDeck
        }
        TurnStage::DecideDrawnCard => {
            let Some(drawn) = obs.drawn_card else {
                return CaboAction::DiscardDrawn;
            };

            if let Some(ability) = card_ability(drawn)
                && obs.has_useful_ability_target(ability)
            {
                return CaboAction::DiscardDrawn;
            }

            if let Some((val, slots)) = obs.best_known_matching_group()
                && (val > drawn || (val as usize * slots.len()) > (drawn as usize + 2))
            {
                return CaboAction::ExchangeDrawn {
                    slot_indices: slots,
                };
            }

            if let Some((slot, val)) = obs.highest_known_own()
                && drawn < val
            {
                return CaboAction::ExchangeDrawn {
                    slot_indices: vec![slot],
                };
            }

            if drawn <= 4
                && let Some(&unknown_slot) = obs.unknown_own_slots().first()
            {
                return CaboAction::ExchangeDrawn {
                    slot_indices: vec![unknown_slot],
                };
            }

            CaboAction::DiscardDrawn
        }
        TurnStage::PlaceDiscardCard => {
            let drawn = obs.drawn_card.unwrap_or(13);

            if let Some((val, slots)) = obs.best_known_matching_group()
                && (val >= 2 || (val as usize * slots.len()) > drawn as usize)
            {
                return CaboAction::ExchangeDiscard {
                    slot_indices: slots,
                };
            }

            if let Some((slot, val)) = obs.highest_known_own() {
                let unknowns = obs.unknown_own_slots();
                if val > drawn || unknowns.is_empty() {
                    return CaboAction::ExchangeDiscard {
                        slot_indices: vec![slot],
                    };
                }
                return CaboAction::ExchangeDiscard {
                    slot_indices: vec![unknowns[0]],
                };
            }

            let slot = obs.unknown_own_slots().first().copied().unwrap_or(0);
            CaboAction::ExchangeDiscard {
                slot_indices: vec![slot],
            }
        }
        TurnStage::AbilityPeekOwn => {
            let unknowns = obs.unknown_own_slots();
            if unknowns.is_empty() {
                CaboAction::SkipAbility
            } else {
                let pick = rng.random_range(0..unknowns.len());
                CaboAction::UsePeekOwn {
                    slot_index: unknowns[pick],
                }
            }
        }
        TurnStage::AbilitySpyOther => {
            let unknowns = obs.unknown_other_slots();
            if unknowns.is_empty() {
                CaboAction::SkipAbility
            } else {
                let pick = rng.random_range(0..unknowns.len());
                let (target_player, slot_index) = unknowns[pick].clone();
                CaboAction::UseSpyOther {
                    target_player,
                    slot_index,
                }
            }
        }
        TurnStage::AbilitySwap => {
            if let Some((own_slot, own_val)) = obs.highest_known_own() {
                if let Some((target_player, target_slot, opp_val)) = obs.lowest_known_other()
                    && own_val > opp_val
                {
                    return CaboAction::UseSwap {
                        own_slot,
                        target_player,
                        target_slot,
                    };
                }
                if own_val >= 9 {
                    let unknowns = obs.unknown_other_slots();
                    if !unknowns.is_empty() {
                        let pick = rng.random_range(0..unknowns.len());
                        let (target_player, target_slot) = unknowns[pick].clone();
                        return CaboAction::UseSwap {
                            own_slot,
                            target_player,
                            target_slot,
                        };
                    }
                }
            } else if let Some((target_player, target_slot, opp_val)) = obs.lowest_known_other()
                && opp_val <= 3
                && !obs.own_slots.is_empty()
            {
                return CaboAction::UseSwap {
                    own_slot: 0,
                    target_player,
                    target_slot,
                };
            }

            CaboAction::SkipAbility
        }
    }
}
