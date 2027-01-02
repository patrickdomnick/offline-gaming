use crate::rules::VengeanceRules;
use platform_core::{AvatarId, PlayerId};
use serde::{Deserialize, Serialize};

/// High-level phase of a Flip 7: With a Vengeance match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VengeancePhase {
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
    Flip7,
}

/// Card types in the standalone 108-card Flip 7: With a Vengeance deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VengeanceCard {
    Number { value: u8 },
    SpecialZero,
    Unlucky7,
    Lucky13,
    Minus { value: u8 },
    Div2,
    JustOneMore,
    FlipFour,
    Swap,
    Steal,
    Discard,
}

impl VengeanceCard {
    /// Canonical moddable card key matching `GameDescriptor::card_keys`.
    pub fn card_key(self) -> String {
        match self {
            Self::Number { value } => format!("num_{value}"),
            Self::SpecialZero => "special_zero".to_owned(),
            Self::Unlucky7 => "unlucky_7".to_owned(),
            Self::Lucky13 => "lucky_13".to_owned(),
            Self::Minus { value } => format!("mod_minus{value}"),
            Self::Div2 => "mod_div2".to_owned(),
            Self::JustOneMore => "act_just_one_more".to_owned(),
            Self::FlipFour => "act_flip_four".to_owned(),
            Self::Swap => "act_swap".to_owned(),
            Self::Steal => "act_steal".to_owned(),
            Self::Discard => "act_discard".to_owned(),
        }
    }

    /// Short display label rendered on card faces and TV projections.
    pub fn label(self) -> String {
        match self {
            Self::Number { value } => value.to_string(),
            Self::SpecialZero => "0".to_owned(),
            Self::Unlucky7 => "7".to_owned(),
            Self::Lucky13 => "13".to_owned(),
            Self::Minus { value } => format!("-{value}"),
            Self::Div2 => "÷2".to_owned(),
            Self::JustOneMore => "+1!".to_owned(),
            Self::FlipFour => "FLIP 4".to_owned(),
            Self::Swap => "SWAP".to_owned(),
            Self::Steal => "STEAL".to_owned(),
            Self::Discard => "DISCARD".to_owned(),
        }
    }

    /// Optional subtitle clarifying special rules on the card face.
    pub fn sublabel(self) -> Option<String> {
        match self {
            Self::Number { .. } => None,
            Self::SpecialZero => Some("ZERO LOCK".to_owned()),
            Self::Unlucky7 => Some("UNLUCKY 7".to_owned()),
            Self::Lucky13 => Some("LUCKY 13".to_owned()),
            Self::Minus { .. } => Some("MODIFIER".to_owned()),
            Self::Div2 => Some("HALVE".to_owned()),
            Self::JustOneMore => Some("JUST 1 MORE".to_owned()),
            Self::FlipFour => Some("FORCE 4".to_owned()),
            Self::Swap => Some("TRADE".to_owned()),
            Self::Steal => Some("YOINK".to_owned()),
            Self::Discard => Some("TRASH".to_owned()),
        }
    }

    /// Procedural fallback accent hex matching the sinister Flip 7 Vengeance theme.
    pub fn accent_hex(self) -> &'static str {
        match self {
            Self::Number { value: 1..=4 } => "#38d9a9",
            Self::Number { value: 5..=8 } => "#22b8cf",
            Self::Number { value: 9..=11 } => "#845ef7",
            Self::Number { value: 12..=13 } => "#f76707",
            Self::Number { .. } => "#4c6ef5",
            Self::SpecialZero => "#12131a",
            Self::Unlucky7 => "#ff4d6d",
            Self::Lucky13 => "#ffd43b",
            Self::Minus { .. } => "#e03131",
            Self::Div2 => "#c92a2a",
            Self::JustOneMore => "#f03e3e",
            Self::FlipFour => "#d6336c",
            Self::Swap => "#ae3ec9",
            Self::Steal => "#7048e8",
            Self::Discard => "#e8590c",
        }
    }

    /// Returns `true` if the card counts as a number card in a player's line.
    pub const fn is_number(self) -> bool {
        matches!(
            self,
            Self::Number { .. } | Self::SpecialZero | Self::Unlucky7 | Self::Lucky13
        )
    }

    /// Numeric point contribution for number cards.
    pub const fn numeric_value(self) -> Option<i32> {
        match self {
            Self::Number { value } => Some(value as i32),
            Self::SpecialZero => Some(0),
            Self::Unlucky7 => Some(7),
            Self::Lucky13 => Some(13),
            _ => None,
        }
    }

    /// Returns `true` if this card is a negative modifier assigned to a player's line.
    pub const fn is_modifier(self) -> bool {
        matches!(self, Self::Minus { .. } | Self::Div2)
    }

    /// Returns `true` if this card is a take-that action card.
    pub const fn is_action(self) -> bool {
        matches!(
            self,
            Self::JustOneMore | Self::FlipFour | Self::Swap | Self::Steal | Self::Discard
        )
    }

    /// Returns a card view bundle with precomputed keys, labels, and accent colors.
    pub fn to_view(self) -> CardView {
        CardView {
            card: self,
            card_key: self.card_key(),
            label: self.label(),
            sublabel: self.sublabel(),
            accent_hex: self.accent_hex().to_owned(),
        }
    }
}

/// Self-describing card representation used in player and TV JSON views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardView {
    pub card: VengeanceCard,
    pub card_key: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sublabel: Option<String>,
    pub accent_hex: String,
}

/// Action submitted by a player or bot during a Flip 7: With a Vengeance match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VengeanceAction {
    Hit,
    Stay,
    AssignModifier {
        target_player: PlayerId,
    },
    AssignActionTarget {
        target_player: PlayerId,
    },
    ResolveSwap {
        player_a: PlayerId,
        card_a_idx: usize,
        player_b: PlayerId,
        card_b_idx: usize,
    },
    ResolveSteal {
        target_player: PlayerId,
        card_idx: usize,
    },
    ResolveDiscard {
        target_player: PlayerId,
        card_idx: usize,
    },
    ResolveFlip7Bonus {
        subtract_target: Option<PlayerId>,
    },
}

/// Kind of interactive decision currently blocking the round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PendingPromptKind {
    AssignModifier,
    AssignActionTarget,
    SwapCards,
    StealCard,
    DiscardCard,
    Flip7Bonus,
}

/// One selectable face-up card on the table for Swap, Steal, or Discard prompts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardTargetOption {
    pub player_id: PlayerId,
    pub card_idx: usize,
    pub card: CardView,
}

/// Describes the exact pending choice required before normal turns continue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingPrompt {
    pub kind: PendingPromptKind,
    pub actor_id: PlayerId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<CardView>,
    pub title: String,
    pub description: String,
    pub valid_players: Vec<PlayerId>,
    pub valid_card_targets: Vec<CardTargetOption>,
    pub forced_draws_remaining: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bonus_amount: Option<i32>,
}

/// Public seat summary projected inside player and TV views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerTableView {
    pub id: PlayerId,
    pub name: String,
    pub avatar: AvatarId,
    pub is_bot: bool,
    pub status: PlayerRoundStatus,
    pub cards: Vec<CardView>,
    pub unique_number_count: usize,
    pub holds_special_zero: bool,
    pub holds_unlucky_7: bool,
    pub holds_lucky_13: bool,
    pub must_hit: bool,
    pub projected_round_score: i32,
    pub total_score: i32,
    pub last_round_delta: i32,
    pub status_badge: Option<String>,
}

/// Per-player breakdown produced at the end of a round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerRoundResult {
    pub player_id: PlayerId,
    pub name: String,
    pub status: PlayerRoundStatus,
    pub cards: Vec<CardView>,
    pub number_sum: i32,
    pub had_div2: bool,
    pub minus_total: i32,
    pub flip7_bonus_delta: i32,
    pub zero_locked: bool,
    pub round_delta: i32,
    pub new_total: i32,
    pub is_round_winner: bool,
}

/// Summary of the most recently completed round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundSummary {
    pub round_number: u16,
    pub flip7_player_id: Option<PlayerId>,
    pub flip7_subtract_target: Option<PlayerId>,
    pub deck_exhausted: bool,
    pub player_results: Vec<PlayerRoundResult>,
}

/// Self-sufficient open-table projection sent to a player or spectator client.
/// Never exposes draw deck order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VengeancePlayerView {
    pub phase: VengeancePhase,
    pub round_number: u16,
    pub rules: VengeanceRules,
    pub deck_count: usize,
    pub discard_count: usize,
    pub discard_top: Option<CardView>,
    pub active_player_id: PlayerId,
    pub pending_prompt: Option<PendingPrompt>,
    pub forced_draw_target_id: Option<PlayerId>,
    pub forced_draw_remaining: u8,
    pub players: Vec<PlayerTableView>,
    pub viewer_id: Option<PlayerId>,
    pub can_hit: bool,
    pub can_stay: bool,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}

/// Self-sufficient open-table projection sent to the TV display.
/// Never exposes draw deck order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VengeanceTvView {
    pub phase: VengeancePhase,
    pub round_number: u16,
    pub rules: VengeanceRules,
    pub deck_count: usize,
    pub discard_count: usize,
    pub discard_top: Option<CardView>,
    pub active_player_id: PlayerId,
    pub pending_prompt: Option<PendingPrompt>,
    pub forced_draw_target_id: Option<PlayerId>,
    pub forced_draw_remaining: u8,
    pub players: Vec<PlayerTableView>,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}
