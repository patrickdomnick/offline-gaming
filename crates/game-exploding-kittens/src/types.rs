use crate::rules::EkRules;
use platform_core::{AvatarId, CardKeySpec, PlayerId};
use serde::{Deserialize, Serialize};

/// All 13 playable/hazard card kinds in Exploding Kittens (plus `"back"` for card backs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EkCardKind {
    ExplodingKitten,
    Defuse,
    Nope,
    Attack,
    Skip,
    Favor,
    Shuffle,
    SeeFuture,
    CatTaco,
    CatMelon,
    CatPotato,
    CatBeard,
    CatRainbow,
}

impl EkCardKind {
    /// Returns all 13 card kinds in a consistent UI hand-sorting order.
    pub const fn all_kinds() -> [EkCardKind; 13] {
        [
            Self::Defuse,
            Self::Nope,
            Self::Attack,
            Self::Skip,
            Self::Favor,
            Self::Shuffle,
            Self::SeeFuture,
            Self::CatTaco,
            Self::CatMelon,
            Self::CatPotato,
            Self::CatBeard,
            Self::CatRainbow,
            Self::ExplodingKitten,
        ]
    }

    /// Canonical snake_case card key matching `GameDescriptor::card_keys` and Visual Packs.
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::ExplodingKitten => "exploding_kitten",
            Self::Defuse => "defuse",
            Self::Nope => "nope",
            Self::Attack => "attack",
            Self::Skip => "skip",
            Self::Favor => "favor",
            Self::Shuffle => "shuffle",
            Self::SeeFuture => "see_future",
            Self::CatTaco => "cat_taco",
            Self::CatMelon => "cat_melon",
            Self::CatPotato => "cat_potato",
            Self::CatBeard => "cat_beard",
            Self::CatRainbow => "cat_rainbow",
        }
    }

    /// Human-readable card title.
    pub const fn label(self) -> &'static str {
        match self {
            Self::ExplodingKitten => "Exploding Kitten",
            Self::Defuse => "Defuse",
            Self::Nope => "Nope",
            Self::Attack => "Attack",
            Self::Skip => "Skip",
            Self::Favor => "Favor",
            Self::Shuffle => "Shuffle",
            Self::SeeFuture => "See the Future",
            Self::CatTaco => "Tacocat",
            Self::CatMelon => "Cattermelon",
            Self::CatPotato => "Hairy Potato Cat",
            Self::CatBeard => "Beard Cat",
            Self::CatRainbow => "Rainbow Ralphing Cat",
        }
    }

    /// Short uppercase sublabel displayed on procedural cards.
    pub const fn sublabel(self) -> &'static str {
        match self {
            Self::ExplodingKitten => "BOOM!",
            Self::Defuse => "SAVE",
            Self::Nope => "STOP",
            Self::Attack => "+2 TURNS",
            Self::Skip => "END TURN",
            Self::Favor => "STEAL 1",
            Self::Shuffle => "MIX DECK",
            Self::SeeFuture => "PEEK 3",
            Self::CatTaco
            | Self::CatMelon
            | Self::CatPotato
            | Self::CatBeard
            | Self::CatRainbow => "CAT",
        }
    }

    /// Accent hex color used for procedural card rendering and TV studio cues.
    pub const fn accent_hex(self) -> &'static str {
        match self {
            Self::ExplodingKitten => "#ff2e2e",
            Self::Defuse => "#2ecc71",
            Self::Nope => "#ff4d9e",
            Self::Attack => "#ff7f11",
            Self::Skip => "#22b8cf",
            Self::Favor => "#fcc419",
            Self::Shuffle => "#845ef7",
            Self::SeeFuture => "#3b82f6",
            Self::CatTaco => "#f59f00",
            Self::CatMelon => "#40c057",
            Self::CatPotato => "#a07855",
            Self::CatBeard => "#5c677d",
            Self::CatRainbow => "#e64980",
        }
    }

    /// Category label used in `CardKeySpec`.
    pub const fn category(self) -> &'static str {
        match self {
            Self::ExplodingKitten => "Hazard",
            Self::Defuse => "Defense",
            Self::Nope => "Interrupt",
            Self::Attack | Self::Skip | Self::Favor | Self::Shuffle | Self::SeeFuture => "Action",
            Self::CatTaco
            | Self::CatMelon
            | Self::CatPotato
            | Self::CatBeard
            | Self::CatRainbow => "Cat",
        }
    }

    /// Returns `true` if this card is one of the 5 Cat cards.
    pub const fn is_cat(self) -> bool {
        matches!(
            self,
            Self::CatTaco | Self::CatMelon | Self::CatPotato | Self::CatBeard | Self::CatRainbow
        )
    }

    /// Returns `true` if this card can be played individually with [`EkAction::PlayCard`].
    pub const fn is_single_action(self) -> bool {
        matches!(
            self,
            Self::Attack | Self::Skip | Self::Shuffle | Self::SeeFuture
        )
    }

    /// Sort priority for ordering a player's hand.
    pub const fn sort_order(self) -> u8 {
        match self {
            Self::Defuse => 0,
            Self::Nope => 1,
            Self::Attack => 2,
            Self::Skip => 3,
            Self::Favor => 4,
            Self::Shuffle => 5,
            Self::SeeFuture => 6,
            Self::CatTaco => 7,
            Self::CatMelon => 8,
            Self::CatPotato => 9,
            Self::CatBeard => 10,
            Self::CatRainbow => 11,
            Self::ExplodingKitten => 12,
        }
    }
}

/// Returns all 14 unique moddable card slot specs (`"back"` + 13 card kinds).
pub fn all_card_keys() -> Vec<CardKeySpec> {
    let mut keys = Vec::with_capacity(14);
    keys.push(CardKeySpec::new("back", "Card Back", "Back"));
    for kind in EkCardKind::all_kinds() {
        keys.push(CardKeySpec::new(
            kind.as_key(),
            kind.label(),
            kind.category(),
        ));
    }
    keys
}

/// Current phase or interactive prompt sub-phase of an Exploding Kittens round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EkPhase {
    PlayerTurn,
    NopeWindow,
    FavorGiveCard {
        target_player: PlayerId,
        requester: PlayerId,
    },
    DefuseInsert {
        player: PlayerId,
    },
    Combo3Guess {
        requester: PlayerId,
        target_player: PlayerId,
    },
    Combo5Pick {
        requester: PlayerId,
        eligible_len: usize,
    },
    RoundEnd,
    GameOver,
}

/// Action submitted by a player or bot during an Exploding Kittens match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EkAction {
    /// Play a single Attack, Skip, Shuffle, or See the Future card.
    PlayCard { card: EkCardKind },
    /// Play a Favor card targeting an alive opponent with at least one card.
    PlayFavor { target_player: PlayerId },
    /// Play a combo: 2 matching (random steal), 3 matching (named steal), or 5 different (discard pick).
    PlayCombo {
        cards: Vec<EkCardKind>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target_player: Option<PlayerId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        named_card: Option<EkCardKind>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        discard_index: Option<usize>,
    },
    /// Draw the top card of the deck to satisfy 1 turn owed (cannot be Noped).
    DrawCard,
    /// Play a Nope card during [`EkPhase::NopeWindow`] to cancel or re-enable ("YUP") the pending action.
    PlayNope,
    /// Explicitly pass on playing a Nope card for the current stack level.
    PassNope,
    /// Give a chosen card to the requester during [`EkPhase::FavorGiveCard`].
    GiveFavorCard { card: EkCardKind },
    /// Secretly re-insert a Defused Exploding Kitten (`0` = top of deck, `deck.len()` = bottom).
    InsertKitten { position: usize },
    /// Name a card to steal during [`EkPhase::Combo3Guess`] (if omitted in `PlayCombo`).
    GuessComboCard { card: EkCardKind },
    /// Choose a discard card index during [`EkPhase::Combo5Pick`] (if omitted in `PlayCombo`).
    PickDiscardCard { discard_index: usize },
}

/// Kind of pending action awaiting Nope/Pass responses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PendingActionKind {
    Attack,
    Skip,
    Favor {
        target_player: PlayerId,
    },
    Shuffle,
    SeeFuture,
    Combo2 {
        target_player: PlayerId,
    },
    Combo3 {
        target_player: PlayerId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        named_card: Option<EkCardKind>,
    },
    Combo5 {
        eligible_len: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        discard_index: Option<usize>,
    },
}

impl PendingActionKind {
    pub fn short_label(&self) -> &'static str {
        match self {
            Self::Attack => "Attack",
            Self::Skip => "Skip",
            Self::Favor { .. } => "Favor",
            Self::Shuffle => "Shuffle",
            Self::SeeFuture => "See the Future",
            Self::Combo2 { .. } => "2-Card Combo",
            Self::Combo3 { .. } => "3-Card Combo",
            Self::Combo5 { .. } => "5-Card Combo",
        }
    }

    pub fn target_player(&self) -> Option<&PlayerId> {
        match self {
            Self::Favor { target_player }
            | Self::Combo2 { target_player }
            | Self::Combo3 { target_player, .. } => Some(target_player),
            _ => None,
        }
    }
}

/// Public snapshot of the action currently on the Nope stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingActionView {
    pub requester_id: PlayerId,
    pub requester_name: String,
    pub kind: PendingActionKind,
    pub label: String,
    pub played_cards: Vec<EkCardKind>,
    pub last_actor_id: PlayerId,
    pub last_actor_name: String,
    pub nope_count: u8,
    /// `true` when `nope_count` is odd (currently cancelled unless "YUP"ped back).
    pub currently_cancelled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_discard_card: Option<EkCardKind>,
}

/// Public seat summary projected to phones and TV. Never exposes hand contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EkSeatView {
    pub id: PlayerId,
    pub name: String,
    pub avatar: AvatarId,
    pub is_bot: bool,
    pub alive: bool,
    pub hand_count: usize,
    pub rounds_won: u8,
    pub round_defuses: u16,
    pub defused_recently: bool,
    pub awaiting_nope: bool,
    /// `Some(1)` for round winner, `Some(n)` for last survivor order when eliminated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elimination_rank: Option<usize>,
}

/// Per-player breakdown produced at the end of a round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EkRoundResult {
    pub player_id: PlayerId,
    pub name: String,
    pub survived: bool,
    pub placement: usize,
    pub cards_left: usize,
    pub round_defuses: u16,
    pub rounds_won: u8,
    pub is_round_winner: bool,
}

/// Summary of the most recently completed round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EkRoundSummary {
    pub round_number: u16,
    pub winner_id: PlayerId,
    pub winner_name: String,
    pub player_results: Vec<EkRoundResult>,
}

/// Self-sufficient Exploding Kittens view sent to a player or spectator client.
///
/// Strictly omits opponents' hands, draw deck order, and Defuse insertion positions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EkPlayerView {
    pub phase: EkPhase,
    pub round_number: u16,
    pub rules: EkRules,
    pub deck_count: usize,
    pub discard_top: Option<EkCardKind>,
    pub discard_count: usize,
    /// Full public discard pile from oldest (`0`) to newest (for 5-different combo picking).
    pub discard_list: Vec<EkCardKind>,
    /// Number of discard entries eligible for a 5-card combo pick (`0..combo5_eligible_len`).
    pub combo5_eligible_len: usize,
    pub active_player_id: PlayerId,
    pub turns_owed: u8,
    pub party_pack_active: bool,
    pub exploding_kittens_in_deck: usize,
    pub viewer_id: Option<PlayerId>,
    pub viewer_alive: bool,
    /// Strictly the viewer's own sorted hand (empty for spectators).
    pub your_hand: Vec<EkCardKind>,
    pub can_nope: bool,
    pub can_pass_nope: bool,
    pub awaiting_nope_players: Vec<PlayerId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nope_prompt_summary: Option<String>,
    pub nope_count: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_action: Option<PendingActionView>,
    pub players: Vec<EkSeatView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_winner_id: Option<PlayerId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_round_summary: Option<EkRoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}

/// Public TV display view. Contains zero private hand data, deck order, or Defuse placement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EkTvView {
    pub phase: EkPhase,
    pub round_number: u16,
    pub rules: EkRules,
    pub deck_count: usize,
    pub discard_top: Option<EkCardKind>,
    pub discard_count: usize,
    pub discard_list: Vec<EkCardKind>,
    pub combo5_eligible_len: usize,
    pub active_player_id: PlayerId,
    pub turns_owed: u8,
    pub party_pack_active: bool,
    pub exploding_kittens_in_deck: usize,
    pub awaiting_nope_players: Vec<PlayerId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nope_prompt_summary: Option<String>,
    pub nope_count: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_action: Option<PendingActionView>,
    pub players: Vec<EkSeatView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_winner_id: Option<PlayerId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_round_summary: Option<EkRoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}
