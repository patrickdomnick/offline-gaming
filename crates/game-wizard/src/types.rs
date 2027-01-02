use crate::rules::WizardRules;
use platform_core::{AvatarId, PlayerId};
use serde::{Deserialize, Serialize};

/// The four standard suits in Wizard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WizardSuit {
    Red,
    Yellow,
    Green,
    Blue,
}

impl WizardSuit {
    pub const ALL: [WizardSuit; 4] = [Self::Red, Self::Yellow, Self::Green, Self::Blue];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
        }
    }

    pub const fn label(self) -> &'static str {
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
            Self::Yellow => "#f5b700",
            Self::Green => "#2ed573",
            Self::Blue => "#1e90ff",
        }
    }
}

/// Choice declared when playing the AMIGO Anniversary Shapeshifter card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeshifterChoice {
    Wizard,
    Jester,
}

/// One card in the Wizard 60-card base deck or 67-card AMIGO Anniversary deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WizardCard {
    Suit { suit: WizardSuit, rank: u8 },
    Wizard,
    Jester,
    Dragon,
    Fairy,
    Bomb,
    Werewolf,
    Juggler,
    Cloud,
    Shapeshifter,
}

impl WizardCard {
    /// Canonical moddable card slot key matching `GameDescriptor::card_keys`.
    pub fn card_key(self) -> String {
        match self {
            Self::Suit { suit, rank } => format!("{}_{rank}", suit.as_str()),
            Self::Wizard => "wizard".to_owned(),
            Self::Jester => "jester".to_owned(),
            Self::Dragon => "dragon".to_owned(),
            Self::Fairy => "fairy".to_owned(),
            Self::Bomb => "bomb".to_owned(),
            Self::Werewolf => "werewolf".to_owned(),
            Self::Juggler => "juggler".to_owned(),
            Self::Cloud => "cloud".to_owned(),
            Self::Shapeshifter => "shapeshifter".to_owned(),
        }
    }

    /// Primary label rendered on procedural fallback cards.
    pub fn label(self) -> String {
        match self {
            Self::Suit { rank, .. } => rank.to_string(),
            Self::Wizard => "WIZARD".to_owned(),
            Self::Jester => "JESTER".to_owned(),
            Self::Dragon => "DRAGON".to_owned(),
            Self::Fairy => "FAIRY".to_owned(),
            Self::Bomb => "BOMB".to_owned(),
            Self::Werewolf => "WEREWOLF".to_owned(),
            Self::Juggler => "JUGGLER".to_owned(),
            Self::Cloud => "CLOUD".to_owned(),
            Self::Shapeshifter => "SHAPESHIFTER".to_owned(),
        }
    }

    /// Secondary label rendered on procedural fallback cards.
    pub fn sublabel(self) -> Option<String> {
        Some(match self {
            Self::Suit { suit, .. } => suit.label().to_owned(),
            Self::Wizard => "HIGH".to_owned(),
            Self::Jester => "LOW".to_owned(),
            Self::Dragon => "TOP".to_owned(),
            Self::Fairy => "VS DRG".to_owned(),
            Self::Bomb => "VOID".to_owned(),
            Self::Werewolf => "SWAP".to_owned(),
            Self::Juggler => "7.5".to_owned(),
            Self::Cloud => "9.75".to_owned(),
            Self::Shapeshifter => "W/J".to_owned(),
        })
    }

    /// Accent hex color for UI chips and procedural 3D table cards.
    pub const fn accent_hex(self) -> &'static str {
        match self {
            Self::Suit { suit, .. } => suit.accent_hex(),
            Self::Wizard => "#a855f7",
            Self::Jester => "#94a3b8",
            Self::Dragon => "#ef4444",
            Self::Fairy => "#f472b6",
            Self::Bomb => "#f97316",
            Self::Werewolf => "#6366f1",
            Self::Juggler => "#14b8a6",
            Self::Cloud => "#38bdf8",
            Self::Shapeshifter => "#eab308",
        }
    }

    /// Returns `true` if this card is a standard numbered suit card (`1..=13`).
    pub const fn suit_and_rank(self) -> Option<(WizardSuit, u8)> {
        match self {
            Self::Suit { suit, rank } => Some((suit, rank)),
            _ => None,
        }
    }

    /// Returns `true` for cards that may always be played regardless of led suit.
    pub const fn is_special(self) -> bool {
        !matches!(self, Self::Suit { .. })
    }

    /// Display text for event logs.
    pub fn display_name(self) -> String {
        match self {
            Self::Suit { suit, rank } => format!("{} {rank}", suit.label()),
            Self::Wizard => "Wizard".to_owned(),
            Self::Jester => "Jester".to_owned(),
            Self::Dragon => "Dragon".to_owned(),
            Self::Fairy => "Fairy".to_owned(),
            Self::Bomb => "Bomb".to_owned(),
            Self::Werewolf => "Werewolf".to_owned(),
            Self::Juggler => "Juggler (7.5)".to_owned(),
            Self::Cloud => "Cloud (9.75)".to_owned(),
            Self::Shapeshifter => "Shapeshifter".to_owned(),
        }
    }
}

/// High-level phase of a Wizard match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WizardPhase {
    WerewolfSwap,
    ChooseTrump,
    Bidding,
    Playing,
    JugglerPass,
    CloudAdjust,
    RoundEnd,
    GameOver,
}

/// Action submitted by a player or bot during a Wizard match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WizardAction {
    /// Dealer chooses trump suit (or `None` for No Trump) after a special trump card is flipped.
    ChooseTrump { suit: Option<WizardSuit> },
    /// Holder of Werewolf atomically swaps Werewolf with the revealed trump card and picks trump.
    WerewolfSwap { suit: Option<WizardSuit> },
    /// Player submits their bid for the current round (`0..=round_number`).
    PlaceBid { bid: u8 },
    /// Active player plays a card from their hand by index.
    PlayCard {
        card_index: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        declared_suit: Option<WizardSuit>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shapeshifter_as: Option<ShapeshifterChoice>,
    },
    /// Simultaneous pass triggered after a Juggler trick: choose one card to pass left.
    JugglerPass { card_index: usize },
    /// Winner of a non-bombed Cloud trick adjusts their bid by `+1` or `-1`.
    CloudAdjust { delta: i8 },
}

/// Authoritative record of one card played into a trick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayedCard {
    pub player_idx: usize,
    pub card: WizardCard,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared_suit: Option<WizardSuit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shapeshifter_as: Option<ShapeshifterChoice>,
}

/// Public view of one card played into a trick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayedCardView {
    pub player_id: PlayerId,
    pub player_name: String,
    pub card: WizardCard,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared_suit: Option<WizardSuit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shapeshifter_as: Option<ShapeshifterChoice>,
}

/// Summary of the most recently completed trick so clients can show the outcome
/// without requiring an extra acknowledge click.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrickSummary {
    pub trick_number: u8,
    pub cards: Vec<PlayedCardView>,
    /// `None` when destroyed by Bomb; otherwise the winning player ID.
    pub winner_id: Option<PlayerId>,
    /// The player who leads the next trick (even when bombed, the would-be winner leads).
    pub next_leader_id: PlayerId,
    pub next_leader_name: String,
    pub bombed: bool,
    pub cloud_triggered: bool,
    pub juggler_triggered: bool,
}

/// Per-player scoring breakdown produced at the end of a round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerRoundResult {
    pub player_id: PlayerId,
    pub name: String,
    pub bid: u8,
    pub tricks_won: u8,
    pub exact_hit: bool,
    pub round_delta: i32,
    pub new_total: i32,
    pub is_winner: bool,
}

/// Summary of the most recently completed round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundSummary {
    pub round_number: u8,
    pub trump_suit: Option<WizardSuit>,
    pub player_results: Vec<PlayerRoundResult>,
}

/// Public seat summary projected inside player and TV views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WizardSeatView {
    pub id: PlayerId,
    pub name: String,
    pub avatar: AvatarId,
    pub is_bot: bool,
    pub is_dealer: bool,
    pub hand_count: usize,
    /// `None` for opponents (and TV) during hidden bidding until all bids lock in.
    pub current_bid: Option<u8>,
    pub bid_locked: bool,
    pub tricks_won: u8,
    pub total_score: i32,
    pub last_round_delta: i32,
    pub juggler_pass_locked: bool,
}

/// Self-sufficient Wizard projection sent to a player or spectator client.
/// Opponents' hands are never exposed, and opponents' bids stay hidden during
/// simultaneous hidden bidding until every player locks in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WizardPlayerView {
    pub phase: WizardPhase,
    pub round_number: u8,
    pub total_rounds: u8,
    pub trick_number: u8,
    pub rules: WizardRules,
    pub deck_count: usize,
    pub dealer_id: PlayerId,
    pub active_player_id: PlayerId,
    pub current_leader_id: PlayerId,
    pub trump_card: Option<WizardCard>,
    pub trump_suit: Option<WizardSuit>,
    pub led_suit: Option<WizardSuit>,
    pub suit_constraint_active: bool,
    pub forbidden_bid: Option<u8>,
    pub bids_hidden: bool,
    /// `None` while hidden bids have not yet been revealed.
    pub bids_total: Option<u8>,
    pub current_trick: Vec<PlayedCardView>,
    pub last_trick_winner: Option<PlayerId>,
    pub last_trick_summary: Option<TrickSummary>,
    pub players: Vec<WizardSeatView>,
    pub viewer_id: Option<PlayerId>,
    pub hand: Vec<WizardCard>,
    pub legal_card_indices: Vec<usize>,
    pub current_bid: Option<u8>,
    pub tricks_won: u8,
    pub cloud_allowed_deltas: Vec<i8>,
    pub juggler_pass_needed: bool,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}

/// Self-sufficient Wizard projection sent to the browser `/tv` display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WizardTvView {
    pub phase: WizardPhase,
    pub round_number: u8,
    pub total_rounds: u8,
    pub trick_number: u8,
    pub rules: WizardRules,
    pub deck_count: usize,
    pub dealer_id: PlayerId,
    pub active_player_id: PlayerId,
    pub current_leader_id: PlayerId,
    pub trump_card: Option<WizardCard>,
    pub trump_suit: Option<WizardSuit>,
    pub led_suit: Option<WizardSuit>,
    pub suit_constraint_active: bool,
    pub forbidden_bid: Option<u8>,
    pub bids_hidden: bool,
    pub bids_total: Option<u8>,
    pub current_trick: Vec<PlayedCardView>,
    pub last_trick_winner: Option<PlayerId>,
    pub last_trick_summary: Option<TrickSummary>,
    pub players: Vec<WizardSeatView>,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}
