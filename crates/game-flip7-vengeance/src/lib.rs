//! Deterministic, WASM-safe Flip 7: With a Vengeance ("Totally Evil" / "Voll Fies")
//! game engine implementing [`platform_core::GameModule`].

pub mod bot;
pub mod engine;
pub mod rules;
pub mod types;

pub use engine::{
    Flip7VengeanceGame, LineScoreBreakdown, MAX_PLAYERS, MIN_PLAYERS, PendingTask, VengeanceState,
    build_standard_deck, compute_line_score, holds_lucky_13, holds_special_zero, holds_unlucky_7,
    unique_number_count,
};
pub use rules::{GAME_ID, VengeanceEndMode, VengeanceRules, built_in_presets, rule_schema};
pub use types::{
    CardTargetOption, CardView, PendingPrompt, PendingPromptKind, PlayerRoundResult,
    PlayerRoundStatus, PlayerTableView, RoundSummary, VengeanceAction, VengeanceCard,
    VengeancePhase, VengeancePlayerView, VengeanceTvView,
};
