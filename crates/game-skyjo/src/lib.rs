//! Deterministic, WASM-safe Skyjo game engine implementing
//! [`platform_core::GameModule`].

#[cfg(feature = "engine")]
pub mod bot;
#[cfg(feature = "engine")]
pub mod engine;
pub mod rules;
pub mod types;

#[cfg(feature = "engine")]
pub use engine::{GridSlot, MAX_PLAYERS, MIN_PLAYERS, SkyjoGame, SkyjoState, build_standard_deck};
pub use rules::{GAME_ID, SkyjoEndMode, SkyjoRules, built_in_presets, rule_schema};
pub use types::{
    GRID_COLS, GRID_ROWS, GRID_SIZE, PlayerRoundResult, PlayerTableView, RoundSummary, SkyjoAction,
    SkyjoPhase, SkyjoPlayerView, SkyjoTvView, TurnStage, VisibleGridSlot, card_accent_hex,
    card_key,
};
