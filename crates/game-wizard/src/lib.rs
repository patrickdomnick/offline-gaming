//! Deterministic, WASM-safe Wizard trick-taking game engine implementing
//! [`platform_core::GameModule`]. Supports the official 60-card Ken Fisher / AMIGO
//! deck plus the optional 7 AMIGO Anniversary special cards.

#[cfg(feature = "engine")]
pub mod bot;
#[cfg(feature = "engine")]
pub mod engine;
pub mod rules;
pub mod types;

#[cfg(feature = "engine")]
pub use engine::{
    LedSuitState, MAX_PLAYERS, MIN_PLAYERS, TrickOutcome, WizardGame, WizardState, build_deck,
    calculate_round_score, compute_led_suit, compute_total_rounds, determine_trick_winner,
    is_card_legal, legal_card_indices,
};
pub use rules::{GAME_ID, WizardRules, built_in_presets, rule_schema};
pub use types::{
    PlayedCard, PlayedCardView, PlayerRoundResult, RoundSummary, ShapeshifterChoice, TrickSummary,
    WizardAction, WizardCard, WizardPhase, WizardPlayerView, WizardSeatView, WizardSuit,
    WizardTvView,
};
