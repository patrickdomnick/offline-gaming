use crate::rules::NopeRules;
use platform_core::{AvatarId, PlayerId};
use serde::{Deserialize, Serialize};

/// High-level phase of a NOPE! match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NopePhase {
    Playing,
    RoundEnd,
    GameOver,
}

/// The four card colors in NOPE!.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NopeColor {
    Red,
    Blue,
    Yellow,
    Green,
}

impl NopeColor {
    /// Canonical ordered list of all four colors.
    pub const ALL: [NopeColor; 4] = [
        NopeColor::Red,
        NopeColor::Blue,
        NopeColor::Yellow,
        NopeColor::Green,
    ];

    /// Canonical ordered list of the six dual-color combinations.
    pub const PAIRS: [(NopeColor, NopeColor); 6] = [
        (NopeColor::Red, NopeColor::Blue),
        (NopeColor::Red, NopeColor::Yellow),
        (NopeColor::Red, NopeColor::Green),
        (NopeColor::Blue, NopeColor::Yellow),
        (NopeColor::Blue, NopeColor::Green),
        (NopeColor::Yellow, NopeColor::Green),
    ];

    /// Lowercase snake_case identifier used inside card keys.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Blue => "blue",
            Self::Yellow => "yellow",
            Self::Green => "green",
        }
    }

    /// Uppercase display label used in banners and requirement text.
    pub const fn upper_label(self) -> &'static str {
        match self {
            Self::Red => "RED",
            Self::Blue => "BLUE",
            Self::Yellow => "YELLOW",
            Self::Green => "GREEN",
        }
    }

    /// Procedural fallback hex accent color for rendering.
    pub const fn accent_hex(self) -> &'static str {
        match self {
            Self::Red => "#ff4757",
            Self::Blue => "#339af0",
            Self::Yellow => "#ffd43b",
            Self::Green => "#2ecc71",
        }
    }
}

/// Variant details for a single NOPE! card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NopeCardKind {
    Single {
        color: NopeColor,
        count: u8,
    },
    Dual {
        color_a: NopeColor,
        color_b: NopeColor,
        count: u8,
    },
    Reset,
    Invisible {
        color: NopeColor,
    },
    Nominate,
}

/// Self-describing card representation containing its Visual Pack `card_key` and variant data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NopeCard {
    pub card_key: String,
    pub kind: NopeCardKind,
}

impl NopeCard {
    /// Creates a single-color number card (`c_{color}_{count}`).
    pub fn single(color: NopeColor, count: u8) -> Self {
        Self {
            card_key: format!("c_{}_{}", color.as_str(), count),
            kind: NopeCardKind::Single { color, count },
        }
    }

    /// Creates a dual-color number card (`d_{c1}_{c2}_{count}`), normalizing color pair order.
    pub fn dual(color_a: NopeColor, color_b: NopeColor, count: u8) -> Self {
        let (first, second) = if color_a <= color_b {
            (color_a, color_b)
        } else {
            (color_b, color_a)
        };
        Self {
            card_key: format!("d_{}_{}_{}", first.as_str(), second.as_str(), count),
            kind: NopeCardKind::Dual {
                color_a: first,
                color_b: second,
                count,
            },
        }
    }

    /// Creates a multicolor Reset action card (`act_reset`).
    pub fn reset() -> Self {
        Self {
            card_key: "act_reset".to_owned(),
            kind: NopeCardKind::Reset,
        }
    }

    /// Creates a colored Invisible action card (`act_invisible_{color}`).
    pub fn invisible(color: NopeColor) -> Self {
        Self {
            card_key: format!("act_invisible_{}", color.as_str()),
            kind: NopeCardKind::Invisible { color },
        }
    }

    /// Creates a multicolor Nominate action card (`act_nominate`).
    pub fn nominate() -> Self {
        Self {
            card_key: "act_nominate".to_owned(),
            kind: NopeCardKind::Nominate,
        }
    }

    /// Returns `true` if this card can be played as part of a set for `color`.
    /// Multicolor action cards (`Reset`, `Nominate`) do not match colors inside sets.
    pub fn matches_color(&self, color: NopeColor) -> bool {
        match self.kind {
            NopeCardKind::Single { color: c, .. } => c == color,
            NopeCardKind::Dual {
                color_a, color_b, ..
            } => color_a == color || color_b == color,
            NopeCardKind::Invisible { color: c } => c == color,
            NopeCardKind::Reset | NopeCardKind::Nominate => false,
        }
    }

    /// Returns `true` for the 12 special action cards.
    pub fn is_action(&self) -> bool {
        matches!(
            self.kind,
            NopeCardKind::Reset | NopeCardKind::Invisible { .. } | NopeCardKind::Nominate
        )
    }

    /// Returns `true` for single-color number cards (which bots try to preserve).
    pub fn is_single_color_number(&self) -> bool {
        matches!(self.kind, NopeCardKind::Single { .. })
    }

    /// Returns `true` for dual-color number cards.
    pub fn is_dual_color_number(&self) -> bool {
        matches!(self.kind, NopeCardKind::Dual { .. })
    }

    /// Returns the colors printed on this card (empty for multicolor `Reset` / `Nominate`).
    pub fn colors(&self) -> Vec<NopeColor> {
        match self.kind {
            NopeCardKind::Single { color, .. } | NopeCardKind::Invisible { color } => vec![color],
            NopeCardKind::Dual {
                color_a, color_b, ..
            } => vec![color_a, color_b],
            NopeCardKind::Reset | NopeCardKind::Nominate => Vec::new(),
        }
    }
}

/// Active play requirement the current player must satisfy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveRequirement {
    pub colors: Vec<NopeColor>,
    pub count: u8,
    pub any_single: bool,
    pub badge_text: String,
}

impl ActiveRequirement {
    /// Builds a requirement allowing any single card to be played.
    pub fn any_single() -> Self {
        Self {
            colors: Vec::new(),
            count: 1,
            any_single: true,
            badge_text: "Play ANY 1 card".to_owned(),
        }
    }

    /// Builds a color-and-count requirement with formatted badge text.
    pub fn colored(colors: Vec<NopeColor>, count: u8) -> Self {
        let color_text = colors
            .iter()
            .map(|c| c.upper_label())
            .collect::<Vec<_>>()
            .join(" or ");
        Self {
            colors,
            count,
            any_single: false,
            badge_text: format!("Play {count} {color_text}"),
        }
    }
}

/// Action submitted by a player or bot during a NOPE! match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NopeAction {
    /// Plays `card_indices` in order; `card_indices.last()` becomes the new discard top card.
    PlaySet { card_indices: Vec<usize> },
    /// Plays a single action card (`Reset`, matching `Invisible`, or `Nominate` with target params).
    PlayAction {
        card_index: usize,
        #[serde(default)]
        nominate_target: Option<PlayerId>,
        #[serde(default)]
        nominate_color: Option<NopeColor>,
        #[serde(default)]
        nominate_count: Option<u8>,
    },
    /// Draws 1 card (or 2 in 2-player mode with `two_player_double_draw`) when unable to play.
    DrawCard,
    /// Ends the turn saying NOPE! after drawing (or when draw piles are empty) and still stuck.
    SayNope,
}

/// Public seat summary exposed to players, spectators, and the TV display.
/// Never includes opponent hand cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NopePlayerTableView {
    pub id: PlayerId,
    pub name: String,
    pub avatar: AvatarId,
    pub is_bot: bool,
    pub hand_count: usize,
    pub eliminated: bool,
    pub round_wins: u8,
    pub is_active: bool,
}

/// Per-player standing recorded at the end of a round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerRoundStanding {
    pub player_id: PlayerId,
    pub name: String,
    pub cards_remaining: usize,
    pub eliminated: bool,
    pub is_round_winner: bool,
    pub round_wins: u8,
    pub is_match_winner: bool,
}

/// Summary of the most recently completed round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NopeRoundSummary {
    pub round_number: u16,
    pub winner_ids: Vec<PlayerId>,
    pub standings: Vec<PlayerRoundStanding>,
}

/// Self-sufficient NOPE! projection sent to a player or spectator client.
/// Opponents' cards are stripped completely; spectators receive an empty `viewer_hand`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NopePlayerView {
    pub phase: NopePhase,
    pub round_number: u16,
    pub rules: NopeRules,
    pub effective_starting_hand_size: u8,
    pub draw_penalty_count: u8,
    pub deck_count: usize,
    pub discard_top: Option<NopeCard>,
    pub underlying_card: Option<NopeCard>,
    pub discard_count: usize,
    pub requirement: ActiveRequirement,
    pub nominated_by: Option<PlayerId>,
    pub active_player_id: PlayerId,
    pub players: Vec<NopePlayerTableView>,
    pub viewer_id: Option<PlayerId>,
    pub viewer_hand: Vec<NopeCard>,
    pub can_play_set: bool,
    pub can_play_action: bool,
    pub must_draw: bool,
    pub can_say_nope: bool,
    pub drew_this_turn: bool,
    pub last_round_summary: Option<NopeRoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}

/// Self-sufficient NOPE! public table projection sent to the TV display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NopeTvView {
    pub phase: NopePhase,
    pub round_number: u16,
    pub rules: NopeRules,
    pub effective_starting_hand_size: u8,
    pub draw_penalty_count: u8,
    pub deck_count: usize,
    pub discard_top: Option<NopeCard>,
    pub underlying_card: Option<NopeCard>,
    pub discard_count: usize,
    pub requirement: ActiveRequirement,
    pub nominated_by: Option<PlayerId>,
    pub active_player_id: PlayerId,
    pub players: Vec<NopePlayerTableView>,
    pub drew_this_turn: bool,
    pub last_round_summary: Option<NopeRoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}
