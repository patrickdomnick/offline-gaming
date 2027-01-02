use crate::rules::SkyjoRules;
use platform_core::{AvatarId, PlayerId};
use serde::{Deserialize, Serialize};

/// Grid dimensions for every player's Skyjo layout (`3 rows x 4 cols`, row-major `0..12`).
pub const GRID_COLS: usize = 4;
pub const GRID_ROWS: usize = 3;
pub const GRID_SIZE: usize = GRID_COLS * GRID_ROWS;

/// Canonical card key matching [`platform_core::GameDescriptor::card_keys`].
pub fn card_key(value: i8) -> String {
    match value {
        -2 => "skyjo_neg2".to_owned(),
        -1 => "skyjo_neg1".to_owned(),
        v => format!("skyjo_{v}"),
    }
}

/// Accent color tier matching Skyjo card values.
pub fn card_accent_hex(value: i8) -> &'static str {
    match value {
        -2 | -1 => "#6366f1", // indigo
        0 => "#22b8cf",       // cyan
        1..=4 => "#40c057",   // green
        5..=8 => "#ffd43b",   // yellow
        9..=12 => "#ff5757",  // red
        _ => "#4c6ef5",
    }
}

/// High-level phase of a Skyjo match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkyjoPhase {
    InitialReveal,
    Playing,
    RoundEnd,
    GameOver,
}

/// Sub-stage of the active player's turn during [`SkyjoPhase::Playing`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnStage {
    ChooseAction,
    DecideDrawnCard,
    PlaceDiscardCard,
}

/// Action submitted by a player or bot during a Skyjo match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SkyjoAction {
    RevealInitial { slot_index: usize },
    DrawDeck,
    TakeDiscard,
    SwapGrid { slot_index: usize },
    DiscardAndFlip { slot_index: usize },
}

/// Projected view of a single grid slot.
///
/// `value` is strictly `None` whenever the slot is hidden or cleared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisibleGridSlot {
    pub face_up: bool,
    pub cleared: bool,
    pub value: Option<i8>,
}

/// Public seat summary projected inside player and TV views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerTableView {
    pub id: PlayerId,
    pub name: String,
    pub avatar: AvatarId,
    pub is_bot: bool,
    /// Always 12 slots in row-major order (`col = idx % 4`, `row = idx / 4`).
    pub cards: Vec<VisibleGridSlot>,
    pub visible_sum: i32,
    pub hidden_count: u8,
    pub cleared_columns: u8,
    pub total_score: i32,
    pub last_round_score: i32,
    pub is_opener: bool,
    pub initial_revealed_count: u8,
    pub initial_ready: bool,
}

/// Per-player breakdown produced at the end of a round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerRoundResult {
    pub player_id: PlayerId,
    pub name: String,
    /// 12 row-major slots; `None` indicates a cleared slot, `Some(value)` a scored card.
    pub cards: Vec<Option<i8>>,
    pub columns_cleared: u8,
    pub raw_sum: i32,
    pub doubled: bool,
    pub round_delta: i32,
    pub new_total: i32,
    pub is_winner: bool,
}

/// Summary of the most recently completed round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundSummary {
    pub round_number: u16,
    pub opener_id: Option<PlayerId>,
    pub opener_doubled: bool,
    pub player_results: Vec<PlayerRoundResult>,
}

/// Self-sufficient Skyjo table projection sent to a player or spectator client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkyjoPlayerView {
    pub phase: SkyjoPhase,
    pub round_number: u16,
    pub rules: SkyjoRules,
    pub deck_count: usize,
    pub discard_top: Option<i8>,
    pub discard_count: usize,
    /// Populated during [`SkyjoPhase::Playing`]; `None` in other phases.
    pub active_player_id: Option<PlayerId>,
    pub turn_stage: TurnStage,
    pub opener_id: Option<PlayerId>,
    pub final_turns_left: Option<usize>,
    /// Populated only for the active player when holding a drawn deck card or taken discard card.
    pub drawn_card: Option<i8>,
    pub drawn_from_discard: bool,
    /// Publicly visible card value when the active player took from the discard pile.
    pub drawn_discard_card: Option<i8>,
    pub grid_cols: u8,
    pub grid_rows: u8,
    pub players: Vec<PlayerTableView>,
    pub viewer_id: Option<PlayerId>,
    pub viewer_initial_reveals_remaining: u8,
    pub viewer_ready: bool,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}

/// Self-sufficient Skyjo table projection sent to the TV display (never exposes deck-drawn cards).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkyjoTvView {
    pub phase: SkyjoPhase,
    pub round_number: u16,
    pub rules: SkyjoRules,
    pub deck_count: usize,
    pub discard_top: Option<i8>,
    pub discard_count: usize,
    /// Populated during [`SkyjoPhase::Playing`]; `None` in other phases.
    pub active_player_id: Option<PlayerId>,
    pub turn_stage: TurnStage,
    pub opener_id: Option<PlayerId>,
    pub final_turns_left: Option<usize>,
    pub active_has_drawn_card: bool,
    pub drawn_from_discard: bool,
    pub drawn_discard_card: Option<i8>,
    pub grid_cols: u8,
    pub grid_rows: u8,
    pub players: Vec<PlayerTableView>,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}
