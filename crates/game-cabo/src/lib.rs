//! Deterministic, WASM-safe CABO (Second Edition) game engine implementing
//! [`platform_core::GameModule`].

#[cfg(feature = "engine")]
pub mod bot;
#[cfg(feature = "engine")]
pub mod engine;
pub mod rules;
pub mod types;

#[cfg(feature = "engine")]
pub use engine::{CaboGame, CaboState, CardState, build_standard_deck};
pub use rules::{CaboEndMode, CaboRules, GAME_ID, built_in_presets, rule_schema};
pub use types::{
    CaboAction, CaboPhase, CaboPlayerView, CaboTvView, CardAbility, PlayerRoundResult,
    PlayerTableView, RoundSummary, TurnStage, VisibleCardSlot, card_ability,
};
