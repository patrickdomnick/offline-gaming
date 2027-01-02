//! Deterministic, WASM-safe NOPE! reverse-shedding knockout game engine
//! implementing [`platform_core::GameModule`].

#[cfg(feature = "engine")]
pub mod bot;
#[cfg(feature = "engine")]
pub mod engine;
pub mod rules;
pub mod types;

#[cfg(feature = "engine")]
pub use engine::{
    MAX_PLAYERS, MIN_PLAYERS, NopeGame, NopeState, build_deck, build_standard_deck,
    can_draw_from_piles, current_requirement, has_valid_action, has_valid_set,
    underlying_card_if_invisible,
};
pub use rules::{GAME_ID, NopeRules, built_in_presets, rule_schema};
pub use types::{
    ActiveRequirement, NopeAction, NopeCard, NopeCardKind, NopeColor, NopePhase,
    NopePlayerTableView, NopePlayerView, NopeRoundSummary, NopeTvView, PlayerRoundStanding,
};
