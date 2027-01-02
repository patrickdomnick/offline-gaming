//! Deterministic, WASM-safe Exploding Kittens game engine implementing
//! [`platform_core::GameModule`] with auto-scaling Base (2–5p) and Party Pack (6–8p) decks
//! and strict turn-based Nope/Yup interrupt windows.

#[cfg(feature = "engine")]
pub mod bot;
#[cfg(feature = "engine")]
pub mod engine;
pub mod rules;
pub mod types;

#[cfg(feature = "engine")]
pub use engine::{
    EkState, ExplodingKittensGame, MAX_PLAYERS, MIN_PLAYERS, PendingAction, build_deck_parts,
    is_party_pack,
};
pub use rules::{EkRules, GAME_ID, built_in_presets, rule_schema};
pub use types::{
    EkAction, EkCardKind, EkPhase, EkPlayerView, EkRoundResult, EkRoundSummary, EkSeatView,
    EkTvView, PendingActionKind, PendingActionView, all_card_keys,
};
