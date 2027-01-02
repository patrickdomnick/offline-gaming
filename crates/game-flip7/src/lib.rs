//! Deterministic, WASM-safe Flip 7 game engine implementing
//! [`platform_core::GameModule`].

#[cfg(feature = "engine")]
pub mod bot;
#[cfg(feature = "engine")]
pub mod engine;
pub mod rules;
pub mod types;

#[cfg(feature = "engine")]
pub use engine::{
    FLIP7_TARGET_COUNT, Flip7Game, Flip7State, MAX_PLAYERS, MIN_PLAYERS, PendingActionState,
    QueuedStep, ScoreBreakdown, build_standard_deck, calculate_hand_score, count_distinct_numbers,
    has_number, has_second_chance, has_times_two,
};
pub use rules::{Flip7EndMode, Flip7Rules, GAME_ID, built_in_presets, rule_schema};
pub use types::{
    ActionKind, CardView, Flip7Action, Flip7Card, Flip7Phase, Flip7PlayerView, Flip7SeatView,
    Flip7TvView, ModifierKind, PendingActionView, PlayerRoundResult, PlayerRoundStatus,
    RoundSummary, card_accent_hex, card_key, card_label, descriptor_card_keys,
};
