use crate::{GameDescriptor, PlayerId, PlayerInfo, RevealReason, RuleValue, SfxCue};
use serde::{Serialize, de::DeserializeOwned};
use std::collections::BTreeMap;
use thiserror::Error;

/// Error returned when a player or host submits an invalid game action.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum GameActionError {
    #[error("not your turn")]
    NotYourTurn,
    #[error("invalid action in current phase: {0}")]
    InvalidPhase(String),
    #[error("invalid target: {0}")]
    InvalidTarget(String),
    #[error("invalid action payload: {0}")]
    InvalidPayload(String),
    #[error("game rule violation: {0}")]
    RuleViolation(String),
}

/// Strictly private one-shot reveal produced by a game action (e.g. CABO Peek/Spy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateRevealEvent {
    pub recipient: PlayerId,
    pub owner_id: PlayerId,
    pub slot_index: usize,
    pub card_value: u8,
    pub reason: RevealReason,
}

/// Outcome event emitted when a game action succeeds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameEvent {
    pub summary: String,
    pub sfx: SfxCue,
    pub private_reveal: Option<PrivateRevealEvent>,
}

impl GameEvent {
    pub fn public(summary: impl Into<String>, sfx: SfxCue) -> Self {
        Self {
            summary: summary.into(),
            sfx,
            private_reveal: None,
        }
    }

    pub fn with_reveal(
        summary: impl Into<String>,
        sfx: SfxCue,
        reveal: PrivateRevealEvent,
    ) -> Self {
        Self {
            summary: summary.into(),
            sfx,
            private_reveal: Some(reveal),
        }
    }
}

/// Strongly-typed game plugin contract implemented by every game (`game-cabo`,
/// and future `game-uno`, `game-skyjo`, `game-flip7`).
pub trait GameModule: Send + Sync + 'static {
    type State: Send + Sync + 'static;
    type Action: Serialize + DeserializeOwned + Send + Sync + 'static;
    type PlayerView: Serialize + DeserializeOwned + Send + Sync + 'static;
    type TvView: Serialize + DeserializeOwned + Send + Sync + 'static;

    /// Returns metadata, rule schema, default rules, and built-in presets.
    fn descriptor(&self) -> GameDescriptor;

    /// Validates a rule configuration before starting or updating lobby settings.
    fn validate_rules(&self, rules: &BTreeMap<String, RuleValue>) -> Result<(), String>;

    /// Initializes a fresh match state with deterministic `seed`.
    fn new_match(
        &self,
        players: &[PlayerInfo],
        rules: &BTreeMap<String, RuleValue>,
        seed: u64,
    ) -> Result<Self::State, String>;

    /// Applies a single player action atomically and emits public/private events.
    fn apply_action(
        &self,
        state: &mut Self::State,
        player_id: &PlayerId,
        action: Self::Action,
    ) -> Result<Vec<GameEvent>, GameActionError>;

    /// Advances from a completed round into the next round (if the match is not over).
    fn start_next_round(
        &self,
        state: &mut Self::State,
        seed: u64,
    ) -> Result<Vec<GameEvent>, GameActionError>;

    /// Projects state for a specific player (or `None` for spectator).
    /// Implementations MUST strip all hidden information not allowed for `viewer`.
    fn project_for_player(
        &self,
        state: &Self::State,
        viewer: Option<&PlayerId>,
    ) -> Self::PlayerView;

    /// Projects public state for the TV display.
    fn project_for_tv(&self, state: &Self::State) -> Self::TvView;

    /// Returns `true` when the entire match has finished (winner decided).
    fn is_match_over(&self, state: &Self::State) -> bool;

    /// Chooses the next legal action for a bot seat using only information visible to `bot_id`.
    fn bot_decide(
        &self,
        state: &mut Self::State,
        bot_id: &PlayerId,
        rng_seed: u64,
    ) -> Option<Self::Action>;
}
