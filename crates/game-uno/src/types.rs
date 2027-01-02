use crate::rules::UnoRules;
use platform_core::{AvatarId, PlayerId};
use serde::{Deserialize, Serialize};

/// The four standard UNO card colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnoColor {
    Red,
    Yellow,
    Green,
    Blue,
}

impl UnoColor {
    /// All four colors in canonical order.
    pub const ALL: [UnoColor; 4] = [Self::Red, Self::Yellow, Self::Green, Self::Blue];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Blue => "Blue",
        }
    }

    pub const fn accent_hex(self) -> &'static str {
        match self {
            Self::Red => "#ff4757",
            Self::Yellow => "#ffd43b",
            Self::Green => "#2ed573",
            Self::Blue => "#1e90ff",
        }
    }
}

/// Accent color representing an uncolored Wild card or unset opening color.
pub const WILD_ACCENT_HEX: &str = "#a855f7";

/// Kind/symbol of a UNO card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum UnoCardKind {
    Number(u8),
    Skip,
    Reverse,
    DrawTwo,
    Wild,
    WildDrawFour,
}

impl UnoCardKind {
    pub const fn is_wild(self) -> bool {
        matches!(self, Self::Wild | Self::WildDrawFour)
    }

    pub const fn point_value(self) -> u16 {
        match self {
            Self::Number(n) => n as u16,
            Self::Skip | Self::Reverse | Self::DrawTwo => 20,
            Self::Wild | Self::WildDrawFour => 50,
        }
    }
}

/// A single UNO card. Colored cards carry `Some(color)`; Wild cards carry `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UnoCard {
    pub color: Option<UnoColor>,
    pub kind: UnoCardKind,
}

impl UnoCard {
    pub const fn new_colored(color: UnoColor, kind: UnoCardKind) -> Self {
        Self {
            color: Some(color),
            kind,
        }
    }

    pub const fn wild() -> Self {
        Self {
            color: None,
            kind: UnoCardKind::Wild,
        }
    }

    pub const fn wild_draw_four() -> Self {
        Self {
            color: None,
            kind: UnoCardKind::WildDrawFour,
        }
    }

    /// Canonical moddable card key matching `GameDescriptor::card_keys`.
    pub fn card_key(self) -> String {
        match (self.color, self.kind) {
            (_, UnoCardKind::Wild) => "wild".to_owned(),
            (_, UnoCardKind::WildDrawFour) => "wild_draw4".to_owned(),
            (Some(c), UnoCardKind::Number(n)) => format!("{}_{n}", c.as_str()),
            (Some(c), UnoCardKind::Skip) => format!("{}_skip", c.as_str()),
            (Some(c), UnoCardKind::Reverse) => format!("{}_reverse", c.as_str()),
            (Some(c), UnoCardKind::DrawTwo) => format!("{}_draw2", c.as_str()),
            (None, UnoCardKind::Number(n)) => format!("wild_{n}"),
            (None, UnoCardKind::Skip) => "wild_skip".to_owned(),
            (None, UnoCardKind::Reverse) => "wild_reverse".to_owned(),
            (None, UnoCardKind::DrawTwo) => "wild_draw2".to_owned(),
        }
    }

    /// Short face label displayed on cards in phone and TV views.
    pub fn label(self) -> String {
        match self.kind {
            UnoCardKind::Number(n) => n.to_string(),
            UnoCardKind::Skip => "SKIP".to_owned(),
            UnoCardKind::Reverse => "REV".to_owned(),
            UnoCardKind::DrawTwo => "+2".to_owned(),
            UnoCardKind::Wild => "WILD".to_owned(),
            UnoCardKind::WildDrawFour => "+4".to_owned(),
        }
    }

    /// Descriptive sublabel used in 3D table scenes and event feeds.
    pub fn sublabel(self) -> Option<String> {
        match (self.color, self.kind) {
            (Some(c), UnoCardKind::Number(_)) => Some(c.display_name().to_owned()),
            (Some(c), UnoCardKind::Skip) => Some(format!("{} Skip", c.display_name())),
            (Some(c), UnoCardKind::Reverse) => Some(format!("{} Reverse", c.display_name())),
            (Some(c), UnoCardKind::DrawTwo) => Some(format!("{} +2", c.display_name())),
            (_, UnoCardKind::Wild) => Some("Choose Color".to_owned()),
            (_, UnoCardKind::WildDrawFour) => Some("Wild +4".to_owned()),
            (None, _) => None,
        }
    }

    /// Human-readable name for event feed summaries.
    pub fn display_name(self) -> String {
        match (self.color, self.kind) {
            (Some(c), UnoCardKind::Number(n)) => format!("{} {n}", c.display_name()),
            (Some(c), UnoCardKind::Skip) => format!("{} Skip", c.display_name()),
            (Some(c), UnoCardKind::Reverse) => format!("{} Reverse", c.display_name()),
            (Some(c), UnoCardKind::DrawTwo) => format!("{} +2", c.display_name()),
            (_, UnoCardKind::Wild) => "Wild".to_owned(),
            (_, UnoCardKind::WildDrawFour) => "Wild +4".to_owned(),
            (None, _) => self.label(),
        }
    }

    pub const fn accent_hex(self) -> &'static str {
        match self.color {
            Some(c) => c.accent_hex(),
            None => WILD_ACCENT_HEX,
        }
    }

    pub const fn point_value(self) -> u16 {
        self.kind.point_value()
    }

    /// Converts this card into its client-facing view payload.
    pub fn to_view(self) -> UnoCardView {
        UnoCardView {
            card_key: self.card_key(),
            color: self.color,
            kind: self.kind,
            label: self.label(),
            accent_hex: self.accent_hex().to_owned(),
            points: self.point_value(),
        }
    }

    /// Returns `true` if `self` is an exact color + kind match for Jump-In (colored cards only).
    pub fn matches_jump_in(self, top: Self) -> bool {
        self.color.is_some() && self.color == top.color && self.kind == top.kind
    }
}

/// High-level phase of a UNO match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnoPhase {
    Playing,
    RoundEnd,
    GameOver,
}

/// Current direction of turn progression around the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UnoDirection {
    #[default]
    Clockwise,
    CounterClockwise,
}

impl UnoDirection {
    pub const fn reversed(self) -> Self {
        match self {
            Self::Clockwise => Self::CounterClockwise,
            Self::CounterClockwise => Self::Clockwise,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Clockwise => "CLOCKWISE",
            Self::CounterClockwise => "COUNTER-CLOCKWISE",
        }
    }

    pub const fn arrow_label(self) -> &'static str {
        match self {
            Self::Clockwise => "↻ CLOCKWISE",
            Self::CounterClockwise => "↺ COUNTER-CLOCKWISE",
        }
    }
}

/// Action submitted by a player or bot during a UNO match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UnoAction {
    /// Call UNO for yourself (valid while holding 1 card, or pre-calling while holding 2 cards).
    CallUno,
    /// Catch an opponent who dropped to 1 card without calling UNO (+2 penalty when enabled).
    CatchUno { target_player: PlayerId },
    /// Play a card from your hand onto the discard pile.
    PlayCard {
        card_index: usize,
        #[serde(default)]
        chosen_color: Option<UnoColor>,
        #[serde(default)]
        swap_target: Option<PlayerId>,
        #[serde(default)]
        call_uno: bool,
    },
    /// Draw a card from the deck (or accept the accumulated pending draw penalty).
    DrawCard,
    /// Keep the playable card just drawn and end your turn.
    PassAfterDraw,
    /// Play an exact same color and kind card out of turn when `jump_in` is enabled.
    JumpIn { card_index: usize },
}

/// Serialized visible card payload for hands and discard top.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnoCardView {
    pub card_key: String,
    pub color: Option<UnoColor>,
    pub kind: UnoCardKind,
    pub label: String,
    pub accent_hex: String,
    pub points: u16,
}

/// Public seat summary projected inside player and TV views (never exposes hand cards).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnoSeatView {
    pub id: PlayerId,
    pub name: String,
    pub avatar: AvatarId,
    pub is_bot: bool,
    pub hand_count: usize,
    pub total_score: u32,
    pub called_uno: bool,
    pub is_catchable_uno: bool,
}

/// Per-player scoring breakdown at the end of a UNO round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnoPlayerRoundResult {
    pub player_id: PlayerId,
    pub name: String,
    pub remaining_cards: Vec<UnoCardView>,
    pub hand_points: u32,
    pub round_delta: u32,
    pub new_total: u32,
    pub is_winner: bool,
}

/// Summary of the most recently completed round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnoRoundSummary {
    pub round_number: u16,
    pub winner_id: PlayerId,
    pub points_awarded: u32,
    pub deck_deadlock: bool,
    pub player_results: Vec<UnoPlayerRoundResult>,
}

/// Privacy-safe UNO projection sent to a single player or spectator (`viewer: None`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnoPlayerView {
    pub phase: UnoPhase,
    pub round_number: u16,
    pub rules: UnoRules,
    pub direction: UnoDirection,
    pub deck_count: usize,
    pub discard_top: Option<UnoCardView>,
    pub discard_count: usize,
    pub active_color: Option<UnoColor>,
    pub active_color_hex: String,
    pub pending_draw: usize,
    pub pending_draw_kind: Option<UnoCardKind>,
    pub active_player_id: PlayerId,
    pub drawn_card_index: Option<usize>,
    pub can_pass_after_draw: bool,
    pub viewer_id: Option<PlayerId>,
    pub viewer_hand: Vec<UnoCardView>,
    pub playable_indices: Vec<usize>,
    pub jump_in_indices: Vec<usize>,
    pub can_call_uno: bool,
    pub catchable_player_ids: Vec<PlayerId>,
    pub players: Vec<UnoSeatView>,
    pub last_round_summary: Option<UnoRoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}

/// Public UNO projection sent to the TV display (never exposes players' hand cards).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnoTvView {
    pub phase: UnoPhase,
    pub round_number: u16,
    pub rules: UnoRules,
    pub direction: UnoDirection,
    pub deck_count: usize,
    pub discard_top: Option<UnoCardView>,
    pub discard_count: usize,
    pub active_color: Option<UnoColor>,
    pub active_color_hex: String,
    pub pending_draw: usize,
    pub pending_draw_kind: Option<UnoCardKind>,
    pub active_player_id: PlayerId,
    pub players: Vec<UnoSeatView>,
    pub last_round_summary: Option<UnoRoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}
