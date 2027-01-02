use crate::{
    GameDescriptor, PlayerId, PlayerInfo, RevealReason, RuleValue, SceneAnimationHint, SfxCue,
    TableSceneSpec,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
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

/// One privately revealed card (supports single peeks like CABO and multi-card peeks like See the Future).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevealedCard {
    pub card_key: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sublabel: Option<String>,
    pub accent_hex: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numeric_value: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_id: Option<PlayerId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_index: Option<usize>,
}

/// Strictly private one-shot reveal produced by a game action (e.g. CABO Peek/Spy, See the Future).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateRevealEvent {
    pub recipient: PlayerId,
    pub title: String,
    pub subtitle: String,
    pub cards: Vec<RevealedCard>,
    pub reason: RevealReason,
}

/// Outcome event emitted when a game action succeeds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameEvent {
    pub summary: String,
    pub sfx: SfxCue,
    pub private_reveal: Option<PrivateRevealEvent>,
    pub animation_hints: Vec<SceneAnimationHint>,
}

impl GameEvent {
    pub fn public(summary: impl Into<String>, sfx: SfxCue) -> Self {
        Self {
            summary: summary.into(),
            sfx,
            private_reveal: None,
            animation_hints: Vec::new(),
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
            animation_hints: Vec::new(),
        }
    }

    pub fn with_animation(mut self, hint: SceneAnimationHint) -> Self {
        self.animation_hints.push(hint);
        self
    }

    pub fn with_animations(mut self, hints: Vec<SceneAnimationHint>) -> Self {
        self.animation_hints.extend(hints);
        self
    }
}

/// Strongly-typed game plugin contract implemented by every game (`game-cabo`,
/// `game-uno`, `game-flip7`, `game-flip7-vengeance`, `game-nope`, `game-skyjo`,
/// `game-exploding-kittens`, `game-wizard`).
pub trait GameModule: Send + Sync + 'static {
    type State: Send + Sync + 'static;
    type Action: Serialize + DeserializeOwned + Send + Sync + 'static;
    type PlayerView: Serialize + DeserializeOwned + Send + Sync + 'static;
    type TvView: Serialize + DeserializeOwned + Send + Sync + 'static;

    /// Returns metadata, rule schema, default rules, built-in presets, and moddable card keys.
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

    /// Projects public state for the browser `/tv` display.
    fn project_for_tv(&self, state: &Self::State) -> Self::TvView;

    /// Projects a universal 3D table scene for the desktop Bevy 3D TV renderer.
    fn project_table_scene(&self, state: &Self::State) -> TableSceneSpec;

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
