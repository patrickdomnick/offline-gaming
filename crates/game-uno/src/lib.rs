//! Deterministic, WASM-safe UNO game engine implementing
//! [`platform_core::GameModule`].

#[cfg(feature = "engine")]
pub mod bot;
#[cfg(feature = "engine")]
pub mod engine;
pub mod rules;
pub mod types;

#[cfg(feature = "engine")]
pub use engine::{
    MAX_PLAYERS, MIN_PLAYERS, STARTING_HAND_SIZE, UnoGame, UnoState, build_card_keys,
    build_standard_deck,
};
pub use rules::{GAME_ID, UnoRules, UnoScoringMode, built_in_presets, rule_schema};
pub use types::{
    UnoAction, UnoCard, UnoCardKind, UnoCardView, UnoColor, UnoDirection, UnoPhase,
    UnoPlayerRoundResult, UnoPlayerView, UnoRoundSummary, UnoSeatView, UnoTvView, WILD_ACCENT_HEX,
};
