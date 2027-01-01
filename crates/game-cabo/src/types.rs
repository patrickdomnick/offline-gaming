use crate::rules::CaboRules;
use platform_core::{AvatarId, PlayerId};
use serde::{Deserialize, Serialize};

/// High-level phase of a CABO match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaboPhase {
    InitialPeek,
    Playing,
    RoundEnd,
    GameOver,
}

/// Sub-stage of the active player's turn during [`CaboPhase::Playing`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnStage {
    ChooseAction,
    DecideDrawnCard,
    PlaceDiscardCard,
    AbilityPeekOwn,
    AbilitySpyOther,
    AbilitySwap,
}

/// Action submitted by a player or bot during a CABO match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CaboAction {
    InitialPeek {
        slot_index: usize,
    },
    ConfirmReady,
    DrawDeck,
    DrawDiscard,
    CallCabo,
    DiscardDrawn,
    ExchangeDrawn {
        slot_indices: Vec<usize>,
    },
    ExchangeDiscard {
        slot_indices: Vec<usize>,
    },
    UsePeekOwn {
        slot_index: usize,
    },
    UseSpyOther {
        target_player: PlayerId,
        slot_index: usize,
    },
    UseSwap {
        own_slot: usize,
        target_player: PlayerId,
        target_slot: usize,
    },
    SkipAbility,
}

/// Special ability granted when discarding a card drawn from the deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardAbility {
    PeekOwn,
    SpyOther,
    Swap,
}

/// Returns the special ability associated with a card value (7–8 Peek, 9–10 Spy, 11–12 Swap).
pub fn card_ability(value: u8) -> Option<CardAbility> {
    match value {
        7 | 8 => Some(CardAbility::PeekOwn),
        9 | 10 => Some(CardAbility::SpyOther),
        11 | 12 => Some(CardAbility::Swap),
        _ => None,
    }
}

/// Projected view of a single card slot. `value` is strictly `None` whenever `face_up` is `false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisibleCardSlot {
    pub face_up: bool,
    pub value: Option<u8>,
}

/// Public seat summary projected inside player and TV views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerTableView {
    pub id: PlayerId,
    pub name: String,
    pub avatar: AvatarId,
    pub is_bot: bool,
    pub cards: Vec<VisibleCardSlot>,
    pub total_score: u16,
    pub last_round_score: u16,
    pub resets_used: u8,
    pub called_cabo: bool,
    pub initial_peeks_done: u8,
    pub initial_ready: bool,
}

/// Per-player breakdown produced at the end of a round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerRoundResult {
    pub player_id: PlayerId,
    pub name: String,
    pub cards: Vec<u8>,
    pub raw_sum: u16,
    pub round_delta: u16,
    pub reset_triggered: bool,
    pub new_total: u16,
    pub is_winner: bool,
}

/// Summary of the most recently completed round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundSummary {
    pub round_number: u16,
    pub cabo_caller: Option<PlayerId>,
    pub cabo_success: Option<bool>,
    pub kamikaze_player: Option<PlayerId>,
    pub deck_depleted: bool,
    pub player_results: Vec<PlayerRoundResult>,
}

/// Self-sufficient CABO table projection sent to a player or spectator client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaboPlayerView {
    pub phase: CaboPhase,
    pub round_number: u16,
    pub rules: CaboRules,
    pub deck_count: usize,
    pub discard_top: Option<u8>,
    pub discard_count: usize,
    pub active_player_id: PlayerId,
    pub turn_stage: TurnStage,
    pub cabo_caller_id: Option<PlayerId>,
    pub turns_remaining_after_cabo: Option<usize>,
    pub drawn_card: Option<u8>,
    pub pending_ability: Option<CardAbility>,
    pub players: Vec<PlayerTableView>,
    pub viewer_id: Option<PlayerId>,
    pub viewer_peeks_remaining: u8,
    pub viewer_ready: bool,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}

/// Self-sufficient CABO table projection sent to the TV display (never exposes deck-drawn cards).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaboTvView {
    pub phase: CaboPhase,
    pub round_number: u16,
    pub rules: CaboRules,
    pub deck_count: usize,
    pub discard_top: Option<u8>,
    pub discard_count: usize,
    pub active_player_id: PlayerId,
    pub turn_stage: TurnStage,
    pub cabo_caller_id: Option<PlayerId>,
    pub turns_remaining_after_cabo: Option<usize>,
    pub active_has_drawn_card: bool,
    pub drawn_from_discard: bool,
    pub drawn_discard_card: Option<u8>,
    pub pending_ability: Option<CardAbility>,
    pub players: Vec<PlayerTableView>,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}
