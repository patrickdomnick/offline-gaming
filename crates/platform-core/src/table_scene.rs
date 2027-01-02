use crate::{AvatarId, PlayerId};
use serde::{Deserialize, Serialize};

/// High-level adaptive 3D stage layout mode driven by each game and phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StageMode {
    #[default]
    TableRing,
    ActiveHeroGrid,
    EscalationLane,
    DuelFocus,
    HazardShowdown,
    BiddingStage,
    TrickArena,
    RoundPodium,
}

fn default_true() -> bool {
    true
}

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

/// Play direction around the table ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TurnDirection {
    #[default]
    Clockwise,
    CounterClockwise,
}

/// Logical table zone used by animation hints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "zone", rename_all = "snake_case")]
pub enum SceneZone {
    Deck,
    Discard,
    Center,
    Drawn,
    Hand { player_id: PlayerId, slot: usize },
}

/// Transient animation hint emitted by game actions so TV clients play card flights and swaps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SceneAnimationHint {
    MoveCard {
        from: SceneZone,
        to: SceneZone,
        card_key: String,
        #[serde(default)]
        face_up: bool,
        #[serde(default = "default_one_u8")]
        count: u8,
    },
    SwapCards {
        a: SceneZone,
        b: SceneZone,
    },
    FlipCard {
        zone: SceneZone,
        card_key: String,
        face_up: bool,
    },
    SelectCard {
        zone: SceneZone,
        label: String,
    },
    DealBurst {
        count: u8,
    },
}

fn default_one_u8() -> u8 {
    1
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
    /// Optional secondary hex color for split/dual-color cards (e.g. NOPE! dual-color cards).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_accent_hex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_id: Option<PlayerId>,
    #[serde(default)]
    pub is_selected: bool,
    #[serde(default)]
    pub is_highlighted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_index: Option<usize>,
}

impl SceneCard {
    pub fn face_down(owner_id: Option<PlayerId>) -> Self {
        Self {
            card_key: "back".to_owned(),
            face_up: false,
            label: String::new(),
            sublabel: None,
            accent_hex: "#2d3561".to_owned(),
            secondary_accent_hex: None,
            owner_id,
            is_selected: false,
            is_highlighted: false,
            slot_index: None,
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
            secondary_accent_hex: None,
            owner_id,
            is_selected: false,
            is_highlighted: false,
            slot_index: None,
        }
    }

    pub fn with_selected(mut self, is_selected: bool) -> Self {
        self.is_selected = is_selected;
        self
    }

    pub fn with_highlighted(mut self, is_highlighted: bool) -> Self {
        self.is_highlighted = is_highlighted;
        self
    }

    pub fn with_slot(mut self, slot: usize) -> Self {
        self.slot_index = Some(slot);
        self
    }

    pub fn with_secondary_accent(mut self, hex: Option<String>) -> Self {
        self.secondary_accent_hex = hex;
        self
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_player_id: Option<PlayerId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_player_id: Option<PlayerId>,
    #[serde(default)]
    pub turn_direction: TurnDirection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_move_summary: Option<String>,
    #[serde(default)]
    pub animation_seq: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub animation_hints: Vec<SceneAnimationHint>,
    #[serde(default)]
    pub stage_mode: StageMode,
    /// Normalized table drama/tension scalar (`0..=100`) driving lighting, camera, and audio bed.
    #[serde(default)]
    pub tension_level: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_player_id: Option<PlayerId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_player_id: Option<PlayerId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_detail: Option<String>,
    /// Dedicated trump/reference card (e.g. Wizard trump pedestal) separate from the discard pile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trump_card: Option<SceneCard>,
    #[serde(default = "default_true")]
    pub show_direction_ring: bool,
}
