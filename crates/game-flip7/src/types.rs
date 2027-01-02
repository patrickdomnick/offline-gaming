use crate::rules::Flip7Rules;
use platform_core::{AvatarId, CardKeySpec, PlayerId};
use serde::{Deserialize, Serialize};

/// Score modifier cards in the official 94-card Flip 7 deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModifierKind {
    Plus2,
    Plus4,
    Plus6,
    Plus8,
    Plus10,
    Times2,
}

impl ModifierKind {
    pub const ALL: [ModifierKind; 6] = [
        Self::Plus2,
        Self::Plus4,
        Self::Plus6,
        Self::Plus8,
        Self::Plus10,
        Self::Times2,
    ];

    /// Additive bonus for `+N` modifiers, or `0` for `x2`.
    pub const fn plus_value(self) -> u16 {
        match self {
            Self::Plus2 => 2,
            Self::Plus4 => 4,
            Self::Plus6 => 6,
            Self::Plus8 => 8,
            Self::Plus10 => 10,
            Self::Times2 => 0,
        }
    }

    pub const fn card_key(self) -> &'static str {
        match self {
            Self::Plus2 => "mod_plus2",
            Self::Plus4 => "mod_plus4",
            Self::Plus6 => "mod_plus6",
            Self::Plus8 => "mod_plus8",
            Self::Plus10 => "mod_plus10",
            Self::Times2 => "mod_x2",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Plus2 => "+2",
            Self::Plus4 => "+4",
            Self::Plus6 => "+6",
            Self::Plus8 => "+8",
            Self::Plus10 => "+10",
            Self::Times2 => "x2",
        }
    }
}

/// Action cards in the official 94-card Flip 7 deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    Freeze,
    FlipThree,
    SecondChance,
}

impl ActionKind {
    pub const ALL: [ActionKind; 3] = [Self::Freeze, Self::FlipThree, Self::SecondChance];

    pub const fn card_key(self) -> &'static str {
        match self {
            Self::Freeze => "act_freeze",
            Self::FlipThree => "act_flip_three",
            Self::SecondChance => "act_second_chance",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Freeze => "FREEZE",
            Self::FlipThree => "FLIP 3",
            Self::SecondChance => "2ND CHANCE",
        }
    }
}

/// A single card in the official 94-card Flip 7 deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Flip7Card {
    Number(u8),
    Modifier(ModifierKind),
    Action(ActionKind),
}

impl Flip7Card {
    /// Returns the canonical Visual Pack key matching [`descriptor_card_keys`].
    pub fn card_key(self) -> String {
        card_key(self)
    }

    /// Returns the compact display label shown on card faces.
    pub fn label(self) -> String {
        card_label(self)
    }

    /// Returns the hex accent color for procedural card rendering.
    pub const fn accent_hex(self) -> &'static str {
        card_accent_hex(self)
    }

    /// Returns an optional secondary tag for 3D scene cards.
    pub const fn sublabel(self) -> Option<&'static str> {
        match self {
            Self::Number(_) => None,
            Self::Modifier(ModifierKind::Times2) => Some("DOUBLE"),
            Self::Modifier(_) => Some("BONUS"),
            Self::Action(ActionKind::Freeze) => Some("ACTION"),
            Self::Action(ActionKind::FlipThree) => Some("ACTION"),
            Self::Action(ActionKind::SecondChance) => Some("SHIELD"),
        }
    }

    /// Returns `Some(n)` if this is a Number card.
    pub const fn number_value(self) -> Option<u8> {
        match self {
            Self::Number(n) => Some(n),
            _ => None,
        }
    }
}

/// Returns the canonical card key matching `GameDescriptor::card_keys`.
pub fn card_key(card: Flip7Card) -> String {
    match card {
        Flip7Card::Number(n) => format!("num_{n}"),
        Flip7Card::Modifier(m) => m.card_key().to_owned(),
        Flip7Card::Action(a) => a.card_key().to_owned(),
    }
}

/// Returns the short display label for a card.
pub fn card_label(card: Flip7Card) -> String {
    match card {
        Flip7Card::Number(n) => n.to_string(),
        Flip7Card::Modifier(m) => m.label().to_owned(),
        Flip7Card::Action(a) => a.label().to_owned(),
    }
}

/// Returns the procedural accent color hex string for a card.
pub const fn card_accent_hex(card: Flip7Card) -> &'static str {
    match card {
        Flip7Card::Number(0) => "#94a3b8",
        Flip7Card::Number(1..=4) => "#22b8cf",
        Flip7Card::Number(5..=8) => "#38d9a9",
        Flip7Card::Number(9..=11) => "#f59f00",
        Flip7Card::Number(12) => "#ff6b6b",
        Flip7Card::Number(_) => "#4c6ef5",
        Flip7Card::Modifier(ModifierKind::Times2) => "#ffd43b",
        Flip7Card::Modifier(_) => "#ff922b",
        Flip7Card::Action(ActionKind::Freeze) => "#4dabf7",
        Flip7Card::Action(ActionKind::FlipThree) => "#ff4d9e",
        Flip7Card::Action(ActionKind::SecondChance) => "#51cf66",
    }
}

/// Declares all 23 moddable card slot keys for Flip 7.
pub fn descriptor_card_keys() -> Vec<CardKeySpec> {
    let mut keys = Vec::with_capacity(23);
    keys.push(CardKeySpec::new("back", "Card Back", "Back"));
    for n in 0..=12u8 {
        keys.push(CardKeySpec::new(
            format!("num_{n}"),
            n.to_string(),
            "Number",
        ));
    }
    for m in ModifierKind::ALL {
        keys.push(CardKeySpec::new(m.card_key(), m.label(), "Modifier"));
    }
    keys.push(CardKeySpec::new("act_freeze", "Freeze", "Action"));
    keys.push(CardKeySpec::new("act_flip_three", "Flip Three", "Action"));
    keys.push(CardKeySpec::new(
        "act_second_chance",
        "Second Chance",
        "Action",
    ));
    debug_assert_eq!(keys.len(), 23);
    keys
}

/// Enriched card projection carrying both structured data and rendering metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardView {
    pub card: Flip7Card,
    pub card_key: String,
    pub label: String,
    pub accent_hex: String,
}

impl CardView {
    pub fn from_card(card: Flip7Card) -> Self {
        Self {
            card,
            card_key: card_key(card),
            label: card_label(card),
            accent_hex: card_accent_hex(card).to_owned(),
        }
    }
}

/// High-level phase of a Flip 7 match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Flip7Phase {
    Playing,
    RoundEnd,
    GameOver,
}

/// Per-player status within the current round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerRoundStatus {
    Active,
    Stayed,
    Busted,
    FlipSeven,
}

/// Action submitted by a player or bot during a Flip 7 match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Flip7Action {
    Hit,
    Stay,
    AssignActionTarget { target_player: PlayerId },
}

/// Projected prompt when a player must assign a drawn Action card to a valid target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingActionView {
    pub source_player_id: PlayerId,
    pub action: ActionKind,
    pub card: CardView,
    pub valid_target_ids: Vec<PlayerId>,
}

/// Projected seat state for one player in Flip 7 (hands are completely open on the table).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flip7SeatView {
    pub id: PlayerId,
    pub name: String,
    pub avatar: AvatarId,
    pub is_bot: bool,
    pub status: PlayerRoundStatus,
    pub frozen: bool,
    pub cards: Vec<CardView>,
    pub number_count: u8,
    pub has_x2: bool,
    pub has_second_chance: bool,
    pub live_round_score: u16,
    pub total_score: u16,
    pub last_round_score: u16,
}

/// Per-player scoring breakdown recorded at the end of a round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerRoundResult {
    pub player_id: PlayerId,
    pub name: String,
    pub status: PlayerRoundStatus,
    pub frozen: bool,
    pub cards: Vec<CardView>,
    pub number_sum: u16,
    pub has_x2: bool,
    pub plus_modifier_sum: u16,
    pub flip7_bonus: u16,
    pub round_score: u16,
    pub new_total: u16,
    pub is_winner: bool,
}

/// Summary of the most recently completed round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundSummary {
    pub round_number: u16,
    pub flip7_player_id: Option<PlayerId>,
    pub player_results: Vec<PlayerRoundResult>,
}

/// Self-sufficient Flip 7 table projection sent to a player or spectator client.
/// Never exposes upcoming draw deck order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flip7PlayerView {
    pub phase: Flip7Phase,
    pub round_number: u16,
    pub rules: Flip7Rules,
    pub deck_count: usize,
    pub discard_count: usize,
    pub discard_top: Option<CardView>,
    pub active_player_id: PlayerId,
    pub pending_action: Option<PendingActionView>,
    pub queued_action_count: usize,
    pub players: Vec<Flip7SeatView>,
    pub viewer_id: Option<PlayerId>,
    pub can_hit: bool,
    pub can_stay: bool,
    pub must_assign_target: bool,
    pub valid_target_ids: Vec<PlayerId>,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}

/// Self-sufficient Flip 7 table projection sent to the TV display.
/// Never exposes upcoming draw deck order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flip7TvView {
    pub phase: Flip7Phase,
    pub round_number: u16,
    pub rules: Flip7Rules,
    pub deck_count: usize,
    pub discard_count: usize,
    pub discard_top: Option<CardView>,
    pub active_player_id: PlayerId,
    pub pending_action: Option<PendingActionView>,
    pub queued_action_count: usize,
    pub players: Vec<Flip7SeatView>,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}
