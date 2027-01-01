use crate::{AvatarId, PlayerId};
use serde::{Deserialize, Serialize};

/// How a player's visible or face-down cards are arranged on the 3D TV table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum SeatCardLayout {
    #[default]
    Row,
    Grid {
        cols: u8,
        rows: u8,
    },
    Fan,
    Stack,
}

/// Generic card representation projected onto the Bevy 3D table for any game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneCard {
    /// Canonical card key matching `GameDescriptor::card_keys` and Visual Pack filenames.
    pub card_key: String,
    pub face_up: bool,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sublabel: Option<String>,
    /// Hex color tint used for procedural fallback card material (e.g. `"#ff4757"`).
    pub accent_hex: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_id: Option<PlayerId>,
}

impl SceneCard {
    pub fn face_down(owner_id: Option<PlayerId>) -> Self {
        Self {
            card_key: "back".to_owned(),
            face_up: false,
            label: String::new(),
            sublabel: None,
            accent_hex: "#2d3561".to_owned(),
            owner_id,
        }
    }

    pub fn face_up(
        card_key: impl Into<String>,
        label: impl Into<String>,
        sublabel: Option<String>,
        accent_hex: impl Into<String>,
        owner_id: Option<PlayerId>,
    ) -> Self {
        Self {
            card_key: card_key.into(),
            face_up: true,
            label: label.into(),
            sublabel,
            accent_hex: accent_hex.into(),
            owner_id,
        }
    }
}

/// Public state of one player seat around the 3D studio table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneSeat {
    pub player_id: PlayerId,
    pub name: String,
    pub avatar: AvatarId,
    pub is_bot: bool,
    pub connected: bool,
    pub is_active: bool,
    pub is_highlighted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_badge: Option<String>,
    pub score_label: String,
    pub layout: SeatCardLayout,
    pub cards: Vec<SceneCard>,
}

/// Leaderboard entry displayed on the TV Round Summary / Game Over podium.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneStanding {
    pub player_id: PlayerId,
    pub name: String,
    pub avatar: AvatarId,
    pub score: i32,
    pub delta_label: String,
    pub badge: String,
    pub is_winner: bool,
}

/// Universal data-driven 3D table projection produced by every [`crate::GameModule`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableSceneSpec {
    pub game_id: String,
    pub game_title: String,
    pub phase_label: String,
    pub banner_text: Option<String>,
    pub banner_accent_hex: Option<String>,
    pub round_label: String,
    pub deck_count: usize,
    pub deck_back_key: String,
    pub discard_top: Option<SceneCard>,
    pub discard_count: usize,
    pub center_cards: Vec<SceneCard>,
    pub seats: Vec<SceneSeat>,
    pub standings: Vec<SceneStanding>,
    pub show_podium: bool,
    pub can_next_round: bool,
    pub match_over: bool,
    #[serde(default)]
    pub rule_summary: String,
}
