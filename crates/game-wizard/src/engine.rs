use crate::bot::bot_decide;
use crate::rules::{GAME_ID, WizardRules, built_in_presets, rule_schema};
use crate::types::{
    PlayedCard, PlayedCardView, PlayerRoundResult, RoundSummary, ShapeshifterChoice, TrickSummary,
    WizardAction, WizardCard, WizardPhase, WizardPlayerView, WizardSeatView, WizardSuit,
    WizardTvView,
};
use platform_core::{
    CardKeySpec, GameActionError, GameDescriptor, GameEvent, GameModule, PlayerId, PlayerInfo,
    PrivateRevealEvent, RevealReason, RevealedCard, RuleValue, SceneCard, SceneSeat, SceneStanding,
    SeatCardLayout, SfxCue, TableSceneSpec,
};
use rand::SeedableRng;
use rand::seq::SliceRandom;
use rand_chacha::ChaCha8Rng;
use std::collections::BTreeMap;

/// Minimum and maximum seats supported by Wizard.
pub const MIN_PLAYERS: usize = 3;
pub const MAX_PLAYERS: usize = 6;

const BASE_DECK_SIZE: usize = 60;
const ANNIVERSARY_DECK_SIZE: usize = 67;
const MAX_FAN_BACKS: usize = 10;

/// Led suit state derived from cards played so far in the current trick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedSuitState {
    /// Only Jester / Fairy / Bomb played so far (or trick is empty): no suit locked yet.
    Undecided,
    /// A Wizard or Dragon was played before any suit card: no follow-suit constraint.
    NoConstraint,
    /// A suit card (or Juggler/Cloud with declared suit) established the led suit.
    Suit(WizardSuit),
}

/// Resolution result for a completed trick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrickOutcome {
    /// Player who wins the trick (or would have won and still leads next if bombed).
    pub would_be_winner_idx: usize,
    pub bombed: bool,
    pub has_cloud: bool,
    pub has_juggler: bool,
}

/// Complete authoritative state for a Wizard match.
#[derive(Debug, Clone)]
pub struct WizardState {
    pub rules: WizardRules,
    pub players: Vec<PlayerInfo>,
    pub phase: WizardPhase,
    pub round_number: u8,
    pub total_rounds: u8,
    pub trick_number: u8,
    pub dealer_idx: usize,
    pub active_player_idx: usize,
    pub current_leader_idx: usize,
    pub deck: Vec<WizardCard>,
    pub trump_card: Option<WizardCard>,
    pub trump_suit: Option<WizardSuit>,
    pub hands: Vec<Vec<WizardCard>>,
    pub bids: Vec<Option<u8>>,
    pub tricks_won: Vec<u8>,
    pub total_scores: Vec<i32>,
    pub last_round_deltas: Vec<i32>,
    pub current_trick: Vec<PlayedCard>,
    pub last_trick_winner: Option<PlayerId>,
    pub last_trick_summary: Option<TrickSummary>,
    pub pending_juggler_pass: bool,
    pub juggler_passes: Vec<Option<usize>>,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}

/// Builds the official 60-card Wizard deck, optionally extended with the
/// 7 AMIGO Anniversary special cards (67 cards total).
pub fn build_deck(anniversary_cards: bool) -> Vec<WizardCard> {
    let mut deck = Vec::with_capacity(if anniversary_cards {
        ANNIVERSARY_DECK_SIZE
    } else {
        BASE_DECK_SIZE
    });

    for suit in WizardSuit::ALL {
        for rank in 1..=13u8 {
            deck.push(WizardCard::Suit { suit, rank });
        }
    }
    for _ in 0..4 {
        deck.push(WizardCard::Wizard);
    }
    for _ in 0..4 {
        deck.push(WizardCard::Jester);
    }

    if anniversary_cards {
        deck.extend([
            WizardCard::Dragon,
            WizardCard::Fairy,
            WizardCard::Bomb,
            WizardCard::Werewolf,
            WizardCard::Juggler,
            WizardCard::Cloud,
            WizardCard::Shapeshifter,
        ]);
    }

    debug_assert_eq!(
        deck.len(),
        if anniversary_cards {
            ANNIVERSARY_DECK_SIZE
        } else {
            BASE_DECK_SIZE
        }
    );
    deck
}

/// Computes the exact Wizard score delta for one player at the end of a round.
/// Exact bid grants `+(20 + 10 * tricks_won)`; missed bid penalizes `-10 * |tricks_won - bid|`.
pub fn calculate_round_score(bid: u8, tricks_won: u8) -> i32 {
    if tricks_won == bid {
        20 + 10 * i32::from(tricks_won)
    } else {
        -10 * (i32::from(tricks_won) - i32::from(bid)).abs()
    }
}

/// Computes the total rounds in a match for the given player count and rules.
pub fn compute_total_rounds(player_count: usize, rules: &WizardRules) -> u8 {
    let deck_size = if rules.anniversary_cards {
        ANNIVERSARY_DECK_SIZE
    } else {
        BASE_DECK_SIZE
    };
    let full = deck_size / player_count;
    let capped = if rules.max_rounds == 0 {
        full
    } else {
        full.min(usize::from(rules.max_rounds))
    };
    capped as u8
}

/// Determines the led suit constraint from cards played so far in a trick.
pub fn compute_led_suit(trick: &[PlayedCard]) -> LedSuitState {
    for played in trick {
        match played.card {
            WizardCard::Wizard | WizardCard::Dragon => return LedSuitState::NoConstraint,
            WizardCard::Shapeshifter => {
                if played.shapeshifter_as == Some(ShapeshifterChoice::Wizard) {
                    return LedSuitState::NoConstraint;
                }
            }
            WizardCard::Suit { suit, .. } => return LedSuitState::Suit(suit),
            WizardCard::Juggler | WizardCard::Cloud => {
                if let Some(suit) = played.declared_suit {
                    return LedSuitState::Suit(suit);
                }
            }
            WizardCard::Jester | WizardCard::Fairy | WizardCard::Bomb | WizardCard::Werewolf => {}
        }
    }
    LedSuitState::Undecided
}

/// Returns `true` if `hand[card_index]` is legal to play against the current trick.
/// Special cards are always playable; plain suit cards must follow led suit if held.
pub fn is_card_legal(hand: &[WizardCard], card_index: usize, trick: &[PlayedCard]) -> bool {
    let Some(&card) = hand.get(card_index) else {
        return false;
    };
    if card.is_special() {
        return true;
    }
    let Some((suit, _)) = card.suit_and_rank() else {
        return true;
    };
    match compute_led_suit(trick) {
        LedSuitState::Suit(led) if suit != led => !hand
            .iter()
            .any(|c| c.suit_and_rank().is_some_and(|(s, _)| s == led)),
        _ => true,
    }
}

/// Lists every legal card index in `hand` for the current trick.
pub fn legal_card_indices(hand: &[WizardCard], trick: &[PlayedCard]) -> Vec<usize> {
    (0..hand.len())
        .filter(|&i| is_card_legal(hand, i, trick))
        .collect()
}

/// Determines the winning (or would-be winning) seat and special flags for a trick.
pub fn determine_trick_winner(
    trick: &[PlayedCard],
    trump_suit: Option<WizardSuit>,
) -> TrickOutcome {
    assert!(!trick.is_empty(), "trick must contain at least one card");

    let bombed = trick.iter().any(|p| p.card == WizardCard::Bomb);
    let has_cloud = trick.iter().any(|p| p.card == WizardCard::Cloud);
    let has_juggler = trick.iter().any(|p| p.card == WizardCard::Juggler);
    let dragon = trick.iter().find(|p| p.card == WizardCard::Dragon);
    let fairy = trick.iter().find(|p| p.card == WizardCard::Fairy);

    let winner_idx = if let (Some(_), Some(fairy_card)) = (dragon, fairy) {
        // Fairy beats Dragon (and everything else in that trick).
        fairy_card.player_idx
    } else if let Some(dragon_card) = dragon {
        // Dragon beats everything when no Fairy is present.
        dragon_card.player_idx
    } else if let Some(wiz_card) = trick.iter().find(|p| is_effective_wizard(p)) {
        // First Wizard (or Shapeshifter declared Wizard) wins.
        wiz_card.player_idx
    } else {
        let led_suit = match compute_led_suit(trick) {
            LedSuitState::Suit(suit) => Some(suit),
            _ => None,
        };

        let mut best_trump: Option<(usize, u16)> = None;
        let mut best_led: Option<(usize, u16)> = None;

        for played in trick {
            if let Some((suit, scaled_rank)) = effective_suit_and_rank(played) {
                if trump_suit == Some(suit)
                    && best_trump.is_none_or(|(_, best_rank)| scaled_rank > best_rank)
                {
                    best_trump = Some((played.player_idx, scaled_rank));
                }
                if led_suit == Some(suit)
                    && best_led.is_none_or(|(_, best_rank)| scaled_rank > best_rank)
                {
                    best_led = Some((played.player_idx, scaled_rank));
                }
            }
        }

        if let Some((idx, _)) = best_trump {
            idx
        } else if let Some((idx, _)) = best_led {
            idx
        } else if let Some(jester) = trick.iter().find(|p| is_effective_jester(p)) {
            // All Jesters (possibly with Fairy/Bomb): first Jester wins.
            jester.player_idx
        } else {
            trick[0].player_idx
        }
    };

    TrickOutcome {
        would_be_winner_idx: winner_idx,
        bombed,
        has_cloud,
        has_juggler,
    }
}

fn is_effective_wizard(played: &PlayedCard) -> bool {
    played.card == WizardCard::Wizard
        || (played.card == WizardCard::Shapeshifter
            && played.shapeshifter_as == Some(ShapeshifterChoice::Wizard))
}

fn is_effective_jester(played: &PlayedCard) -> bool {
    played.card == WizardCard::Jester
        || (played.card == WizardCard::Shapeshifter
            && played.shapeshifter_as == Some(ShapeshifterChoice::Jester))
}

/// Scales ranks by 4 so Juggler (`7.5` -> `30`) and Cloud (`9.75` -> `39`)
/// compare cleanly as exact integers between integer ranks.
fn effective_suit_and_rank(played: &PlayedCard) -> Option<(WizardSuit, u16)> {
    match played.card {
        WizardCard::Suit { suit, rank } => Some((suit, u16::from(rank) * 4)),
        WizardCard::Juggler => played.declared_suit.map(|s| (s, 30)),
        WizardCard::Cloud => played.declared_suit.map(|s| (s, 39)),
        _ => None,
    }
}

/// Computes the forbidden bid during sequential bidding when `forbidden_even_bid` is active.
pub(crate) fn forbidden_bid_for_state(state: &WizardState) -> Option<u8> {
    if state.phase != WizardPhase::Bidding
        || state.rules.hidden_bidding
        || !state.rules.forbidden_even_bid
    {
        return None;
    }
    let submitted_count = state.bids.iter().filter(|b| b.is_some()).count();
    if submitted_count + 1 != state.players.len() {
        return None;
    }
    let sum: u16 = state.bids.iter().filter_map(|b| *b).map(u16::from).sum();
    let target = u16::from(state.round_number);
    if sum <= target {
        u8::try_from(target - sum).ok()
    } else {
        None
    }
}

/// Unit plugin implementing [`GameModule`] for Wizard.
#[derive(Debug, Default, Clone, Copy)]
pub struct WizardGame;

impl GameModule for WizardGame {
    type State = WizardState;
    type Action = WizardAction;
    type PlayerView = WizardPlayerView;
    type TvView = WizardTvView;

    fn descriptor(&self) -> GameDescriptor {
        let mut card_keys = Vec::with_capacity(62);
        card_keys.push(CardKeySpec::new("back", "Card Back", "Back"));

        for suit in WizardSuit::ALL {
            for rank in 1..=13u8 {
                card_keys.push(CardKeySpec::new(
                    format!("{}_{rank}", suit.as_str()),
                    format!("{} {rank}", suit.label()),
                    suit.label(),
                ));
            }
        }

        card_keys.extend([
            CardKeySpec::new("wizard", "Wizard", "Base Special"),
            CardKeySpec::new("jester", "Jester", "Base Special"),
            CardKeySpec::new("dragon", "Dragon", "Anniversary"),
            CardKeySpec::new("fairy", "Fairy", "Anniversary"),
            CardKeySpec::new("bomb", "Bomb", "Anniversary"),
            CardKeySpec::new("werewolf", "Werewolf", "Anniversary"),
            CardKeySpec::new("juggler", "Juggler (7.5)", "Anniversary"),
            CardKeySpec::new("cloud", "Cloud (9.75)", "Anniversary"),
            CardKeySpec::new("shapeshifter", "Shapeshifter", "Anniversary"),
        ]);
        debug_assert_eq!(card_keys.len(), 62);

        GameDescriptor {
            id: GAME_ID.into(),
            name: "Wizard".into(),
            tagline: "Predict your exact tricks every round — miss by one and pay the price."
                .into(),
            min_players: MIN_PLAYERS,
            max_players: MAX_PLAYERS,
            rule_schema: rule_schema(),
            default_rules: WizardRules::default().to_map(),
            built_in_presets: built_in_presets(),
            card_keys,
        }
    }

    fn validate_rules(&self, rules: &BTreeMap<String, RuleValue>) -> Result<(), String> {
        WizardRules::from_map(rules).map(|_| ())
    }

    fn new_match(
        &self,
        players: &[PlayerInfo],
        rules: &BTreeMap<String, RuleValue>,
        seed: u64,
    ) -> Result<Self::State, String> {
        if players.len() < MIN_PLAYERS || players.len() > MAX_PLAYERS {
            return Err(format!(
                "Wizard requires {MIN_PLAYERS}..={MAX_PLAYERS} players, got {}",
                players.len()
            ));
        }

        let parsed_rules = WizardRules::from_map(rules)?;
        let count = players.len();
        let total_rounds = compute_total_rounds(count, &parsed_rules);

        let mut state = WizardState {
            rules: parsed_rules,
            players: players.to_vec(),
            phase: WizardPhase::Bidding,
            round_number: 1,
            total_rounds,
            trick_number: 1,
            dealer_idx: 0,
            active_player_idx: 1 % count,
            current_leader_idx: 1 % count,
            deck: Vec::new(),
            trump_card: None,
            trump_suit: None,
            hands: vec![Vec::new(); count],
            bids: vec![None; count],
            tricks_won: vec![0; count],
            total_scores: vec![0; count],
            last_round_deltas: vec![0; count],
            current_trick: Vec::new(),
            last_trick_winner: None,
            last_trick_summary: None,
            pending_juggler_pass: false,
            juggler_passes: vec![None; count],
            last_round_summary: None,
            winner_ids: Vec::new(),
        };

        setup_round(&mut state, seed);
        Ok(state)
    }

    fn apply_action(
        &self,
        state: &mut Self::State,
        player_id: &PlayerId,
        action: Self::Action,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        let seat_idx = state
            .players
            .iter()
            .position(|p| &p.id == player_id)
            .ok_or_else(|| GameActionError::InvalidTarget("unknown player seat".into()))?;

        match state.phase {
            WizardPhase::WerewolfSwap => apply_werewolf_swap(state, seat_idx, action),
            WizardPhase::ChooseTrump => apply_choose_trump(state, seat_idx, action),
            WizardPhase::Bidding => apply_bid(state, seat_idx, action),
            WizardPhase::Playing => apply_play_card(state, seat_idx, action),
            WizardPhase::JugglerPass => apply_juggler_pass(state, seat_idx, action),
            WizardPhase::CloudAdjust => apply_cloud_adjust(state, seat_idx, action),
            WizardPhase::RoundEnd => Err(GameActionError::InvalidPhase(
                "round has ended; start the next round".into(),
            )),
            WizardPhase::GameOver => Err(GameActionError::InvalidPhase(
                "match is already over".into(),
            )),
        }
    }

    fn start_next_round(
        &self,
        state: &mut Self::State,
        seed: u64,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        if state.phase != WizardPhase::RoundEnd {
            return Err(GameActionError::InvalidPhase(
                "can only start next round from round_end phase".into(),
            ));
        }

        let count = state.players.len();
        state.dealer_idx = (state.dealer_idx + 1) % count;
        state.round_number = state.round_number.saturating_add(1);
        setup_round(state, seed);

        let dealer_name = &state.players[state.dealer_idx].name;
        let phase_note = match state.phase {
            WizardPhase::WerewolfSwap => {
                let holder = &state.players[state.active_player_idx].name;
                format!("{holder} holds the Werewolf and must swap trump!")
            }
            WizardPhase::ChooseTrump => format!("{dealer_name} must choose the trump suit!"),
            _ => match state.trump_suit {
                Some(suit) => format!("Trump is {}.", suit.label()),
                None => "No Trump this round!".to_owned(),
            },
        };
        Ok(vec![GameEvent::public(
            format!(
                "Round {} of {} dealt by {dealer_name}. {phase_note}",
                state.round_number, state.total_rounds
            ),
            SfxCue::CardDeal,
        )])
    }

    fn project_for_player(
        &self,
        state: &Self::State,
        viewer: Option<&PlayerId>,
    ) -> Self::PlayerView {
        let viewer_idx = viewer.and_then(|v| state.players.iter().position(|p| &p.id == v));
        let bids_hidden = is_bids_hidden(state);
        let bids_total = if bids_hidden {
            None
        } else {
            Some(state.bids.iter().filter_map(|b| *b).sum())
        };

        let (led_suit, suit_constraint_active) = led_suit_flags(&state.current_trick);
        let hand = viewer_idx
            .map(|idx| state.hands[idx].clone())
            .unwrap_or_default();

        let legal_card_indices = match (state.phase, viewer_idx) {
            (WizardPhase::Playing, Some(idx)) if idx == state.active_player_idx => {
                legal_card_indices(&state.hands[idx], &state.current_trick)
            }
            (WizardPhase::JugglerPass, Some(idx))
                if !state.hands[idx].is_empty() && state.juggler_passes[idx].is_none() =>
            {
                (0..state.hands[idx].len()).collect()
            }
            _ => Vec::new(),
        };

        let current_bid = viewer_idx.and_then(|idx| state.bids[idx]);
        let tricks_won = viewer_idx.map(|idx| state.tricks_won[idx]).unwrap_or(0);

        let cloud_allowed_deltas = match (state.phase, viewer_idx) {
            (WizardPhase::CloudAdjust, Some(idx)) if idx == state.active_player_idx => {
                if state.bids[idx].unwrap_or(0) == 0 {
                    vec![1]
                } else {
                    vec![-1, 1]
                }
            }
            _ => Vec::new(),
        };

        let juggler_pass_needed = match (state.phase, viewer_idx) {
            (WizardPhase::JugglerPass, Some(idx)) => {
                !state.hands[idx].is_empty() && state.juggler_passes[idx].is_none()
            }
            _ => false,
        };

        WizardPlayerView {
            phase: state.phase,
            round_number: state.round_number,
            total_rounds: state.total_rounds,
            trick_number: state.trick_number,
            rules: state.rules.clone(),
            deck_count: state.deck.len(),
            dealer_id: state.players[state.dealer_idx].id.clone(),
            active_player_id: state.players[state.active_player_idx].id.clone(),
            current_leader_id: state.players[state.current_leader_idx].id.clone(),
            trump_card: state.trump_card,
            trump_suit: state.trump_suit,
            led_suit,
            suit_constraint_active,
            forbidden_bid: forbidden_bid_for_state(state),
            bids_hidden,
            bids_total,
            current_trick: project_trick_views(state, &state.current_trick),
            last_trick_winner: state.last_trick_winner.clone(),
            last_trick_summary: state.last_trick_summary.clone(),
            players: build_seat_views(state, viewer_idx, bids_hidden),
            viewer_id: viewer.cloned(),
            hand,
            legal_card_indices,
            current_bid,
            tricks_won,
            cloud_allowed_deltas,
            juggler_pass_needed,
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_for_tv(&self, state: &Self::State) -> Self::TvView {
        let bids_hidden = is_bids_hidden(state);
        let bids_total = if bids_hidden {
            None
        } else {
            Some(state.bids.iter().filter_map(|b| *b).sum())
        };
        let (led_suit, suit_constraint_active) = led_suit_flags(&state.current_trick);

        WizardTvView {
            phase: state.phase,
            round_number: state.round_number,
            total_rounds: state.total_rounds,
            trick_number: state.trick_number,
            rules: state.rules.clone(),
            deck_count: state.deck.len(),
            dealer_id: state.players[state.dealer_idx].id.clone(),
            active_player_id: state.players[state.active_player_idx].id.clone(),
            current_leader_id: state.players[state.current_leader_idx].id.clone(),
            trump_card: state.trump_card,
            trump_suit: state.trump_suit,
            led_suit,
            suit_constraint_active,
            forbidden_bid: forbidden_bid_for_state(state),
            bids_hidden,
            bids_total,
            current_trick: project_trick_views(state, &state.current_trick),
            last_trick_winner: state.last_trick_winner.clone(),
            last_trick_summary: state.last_trick_summary.clone(),
            players: build_seat_views(state, None, bids_hidden),
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_table_scene(&self, state: &Self::State) -> TableSceneSpec {
        let phase_label = match state.phase {
            WizardPhase::WerewolfSwap => "WEREWOLF SWAP".to_owned(),
            WizardPhase::ChooseTrump => "CHOOSE TRUMP".to_owned(),
            WizardPhase::Bidding => {
                if state.rules.hidden_bidding {
                    "HIDDEN BIDDING".to_owned()
                } else {
                    "BIDDING".to_owned()
                }
            }
            WizardPhase::Playing => format!("TRICK {}/{}", state.trick_number, state.round_number),
            WizardPhase::JugglerPass => "JUGGLER PASS".to_owned(),
            WizardPhase::CloudAdjust => "CLOUD ADJUST".to_owned(),
            WizardPhase::RoundEnd => "ROUND END".to_owned(),
            WizardPhase::GameOver => "GAME OVER".to_owned(),
        };

        let forbidden_suffix = forbidden_bid_for_state(state)
            .map(|f| format!(" · NO BID {f}"))
            .unwrap_or_default();

        let (banner_text, banner_accent_hex) = match state.phase {
            WizardPhase::WerewolfSwap => {
                let holder = &state.players[state.active_player_idx].name;
                (
                    Some(format!("{holder} swaps WEREWOLF & picks trump!")),
                    Some("#6366f1".to_owned()),
                )
            }
            WizardPhase::ChooseTrump => {
                let dealer = &state.players[state.active_player_idx].name;
                (
                    Some(format!("{dealer} chooses trump suit!")),
                    Some("#a855f7".to_owned()),
                )
            }
            WizardPhase::CloudAdjust => {
                let winner = &state.players[state.active_player_idx].name;
                (
                    Some(format!("CLOUD! {winner} adjusts bid ±1")),
                    Some("#38bdf8".to_owned()),
                )
            }
            WizardPhase::JugglerPass => (
                Some("JUGGLER! Every player passes 1 card left".to_owned()),
                Some("#14b8a6".to_owned()),
            ),
            _ => match state.trump_suit {
                Some(suit) => (
                    Some(format!(
                        "TRUMP: {}{}",
                        suit.label().to_uppercase(),
                        forbidden_suffix
                    )),
                    Some(suit.accent_hex().to_owned()),
                ),
                None => (
                    Some(format!("NO TRUMP{forbidden_suffix}")),
                    Some("#94a3b8".to_owned()),
                ),
            },
        };

        let bids_hidden = is_bids_hidden(state);
        let seats: Vec<platform_core::SceneSeat> = state
            .players
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let is_active = match state.phase {
                    WizardPhase::Bidding if state.rules.hidden_bidding => state.bids[idx].is_none(),
                    WizardPhase::JugglerPass => {
                        !state.hands[idx].is_empty() && state.juggler_passes[idx].is_none()
                    }
                    WizardPhase::RoundEnd | WizardPhase::GameOver => false,
                    _ => idx == state.active_player_idx,
                };
                let is_highlighted = state.last_trick_winner.as_ref().is_some_and(|w| w == &p.id)
                    && matches!(
                        state.phase,
                        WizardPhase::Playing | WizardPhase::CloudAdjust | WizardPhase::JugglerPass
                    );

                let status_badge = match state.phase {
                    WizardPhase::Bidding if bids_hidden => {
                        if state.bids[idx].is_some() {
                            Some("BID LOCKED".to_owned())
                        } else {
                            Some("BIDDING".to_owned())
                        }
                    }
                    WizardPhase::Bidding => match state.bids[idx] {
                        Some(b) => Some(format!("Bid {b} / Won {}", state.tricks_won[idx])),
                        None => Some("BIDDING".to_owned()),
                    },
                    WizardPhase::JugglerPass => {
                        if !state.hands[idx].is_empty() && state.juggler_passes[idx].is_none() {
                            Some("PASS 1".to_owned())
                        } else if !state.hands[idx].is_empty() {
                            Some("PASS LOCKED".to_owned())
                        } else {
                            state.bids[idx]
                                .map(|b| format!("Bid {b} / Won {}", state.tricks_won[idx]))
                        }
                    }
                    WizardPhase::WerewolfSwap if idx == state.active_player_idx => {
                        Some("WEREWOLF".to_owned())
                    }
                    WizardPhase::ChooseTrump if idx == state.active_player_idx => {
                        Some("TRUMP PICK".to_owned())
                    }
                    WizardPhase::CloudAdjust if idx == state.active_player_idx => {
                        Some("CLOUD ±1".to_owned())
                    }
                    _ => {
                        state.bids[idx].map(|b| format!("Bid {b} / Won {}", state.tricks_won[idx]))
                    }
                };

                let cards = (0..state.hands[idx].len().min(MAX_FAN_BACKS))
                    .map(|_| SceneCard::face_down(Some(p.id.clone())))
                    .collect();

                SceneSeat {
                    player_id: p.id.clone(),
                    name: p.name.clone(),
                    avatar: p.avatar,
                    is_bot: p.is_bot,
                    connected: p.connected,
                    is_active,
                    is_highlighted,
                    status_badge,
                    score_label: format!("{} pts", state.total_scores[idx]),
                    layout: SeatCardLayout::Fan,
                    cards,
                }
            })
            .collect();

        let center_cards = if !state.current_trick.is_empty() {
            state
                .current_trick
                .iter()
                .map(|played| {
                    let owner = &state.players[played.player_idx];
                    played_card_to_scene(
                        played.card,
                        played.declared_suit,
                        played.shapeshifter_as,
                        Some(owner.id.clone()),
                    )
                })
                .collect()
        } else if let Some(summary) = &state.last_trick_summary {
            summary
                .cards
                .iter()
                .map(|played| {
                    played_card_to_scene(
                        played.card,
                        played.declared_suit,
                        played.shapeshifter_as,
                        Some(played.player_id.clone()),
                    )
                })
                .collect()
        } else {
            Vec::new()
        };

        let trump_card = state.trump_card.map(|card| {
            let sublabel = match state.trump_suit {
                Some(s) if !matches!(card, WizardCard::Suit { .. }) => {
                    Some(format!("TRUMP · {}", s.label()))
                }
                None if !matches!(card, WizardCard::Suit { .. }) => Some("NO TRUMP".to_owned()),
                _ => card.sublabel(),
            };
            let accent = state
                .trump_suit
                .map(|s| s.accent_hex())
                .unwrap_or_else(|| card.accent_hex());
            SceneCard::face_up(card.card_key(), card.label(), sublabel, accent, None)
        });

        let mut standings: Vec<SceneStanding> = if let Some(summary) = &state.last_round_summary
            && matches!(state.phase, WizardPhase::RoundEnd | WizardPhase::GameOver)
        {
            summary
                .player_results
                .iter()
                .map(|r| {
                    let badge = if r.exact_hit {
                        format!("EXACT ({}/{})", r.tricks_won, r.bid)
                    } else {
                        format!("MISS ({}/{})", r.tricks_won, r.bid)
                    };
                    let delta_label = if r.round_delta >= 0 {
                        format!("+{}", r.round_delta)
                    } else {
                        r.round_delta.to_string()
                    };
                    SceneStanding {
                        player_id: r.player_id.clone(),
                        name: r.name.clone(),
                        avatar: state
                            .players
                            .iter()
                            .find(|p| p.id == r.player_id)
                            .map(|p| p.avatar)
                            .unwrap_or_default(),
                        score: r.new_total,
                        delta_label,
                        badge,
                        is_winner: state.winner_ids.contains(&r.player_id) || r.is_winner,
                    }
                })
                .collect()
        } else {
            state
                .players
                .iter()
                .enumerate()
                .map(|(idx, p)| SceneStanding {
                    player_id: p.id.clone(),
                    name: p.name.clone(),
                    avatar: p.avatar,
                    score: state.total_scores[idx],
                    delta_label: if state.round_number > 1 {
                        if state.last_round_deltas[idx] >= 0 {
                            format!("+{}", state.last_round_deltas[idx])
                        } else {
                            state.last_round_deltas[idx].to_string()
                        }
                    } else {
                        String::new()
                    },
                    badge: String::new(),
                    is_winner: state.winner_ids.contains(&p.id),
                })
                .collect()
        };
        standings.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.name.cmp(&b.name)));

        let rule_summary = format!(
            "Screw Dealer: {} | Hidden Bids: {} | Anniversary: {} | Rounds: {}",
            if state.rules.forbidden_even_bid {
                "On"
            } else {
                "Off"
            },
            if state.rules.hidden_bidding {
                "On"
            } else {
                "Off"
            },
            if state.rules.anniversary_cards {
                "67 cards"
            } else {
                "60 cards"
            },
            state.total_rounds
        );

        let show_podium = matches!(state.phase, WizardPhase::RoundEnd | WizardPhase::GameOver);
        let current_player_id = seats
            .iter()
            .find(|s| s.is_active)
            .map(|s| s.player_id.clone());
        let next_player_id = current_player_id.as_ref().and_then(|curr| {
            let idx = seats.iter().position(|s| &s.player_id == curr)?;
            (seats.len() >= 2).then(|| seats[(idx + 1) % seats.len()].player_id.clone())
        });
        let seats = seats
            .into_iter()
            .map(|mut seat| {
                for (i, card) in seat.cards.iter_mut().enumerate() {
                    card.slot_index = Some(i);
                }
                seat
            })
            .collect();
        let stage_mode = if show_podium {
            platform_core::StageMode::RoundPodium
        } else if matches!(
            state.phase,
            WizardPhase::Bidding | WizardPhase::WerewolfSwap | WizardPhase::ChooseTrump
        ) {
            platform_core::StageMode::BiddingStage
        } else {
            platform_core::StageMode::TrickArena
        };
        let tension_level = if state.round_number >= state.total_rounds {
            82
        } else if !state.current_trick.is_empty()
            && state.current_trick.len() + 1 >= state.players.len()
        {
            70
        } else if matches!(state.phase, WizardPhase::Playing) {
            42
        } else {
            28
        };
        TableSceneSpec {
            game_id: GAME_ID.to_owned(),
            game_title: "Wizard".to_owned(),
            phase_label,
            banner_text,
            banner_accent_hex,
            round_label: format!("Round {}/{}", state.round_number, state.total_rounds),
            deck_count: state.deck.len(),
            deck_back_key: "back".to_owned(),
            discard_top: None,
            discard_count: 0,
            center_cards,
            seats,
            standings,
            show_podium,
            can_next_round: state.phase == WizardPhase::RoundEnd,
            match_over: state.phase == WizardPhase::GameOver,
            rule_summary,
            current_player_id: current_player_id.clone(),
            next_player_id,
            turn_direction: platform_core::TurnDirection::Clockwise,
            stage_mode,
            tension_level,
            focus_player_id: current_player_id,
            trump_card,
            show_direction_ring: false,
            ..TableSceneSpec::default()
        }
    }

    fn is_match_over(&self, state: &Self::State) -> bool {
        state.phase == WizardPhase::GameOver
    }

    fn bot_decide(
        &self,
        state: &mut Self::State,
        bot_id: &PlayerId,
        rng_seed: u64,
    ) -> Option<Self::Action> {
        bot_decide(state, bot_id, rng_seed)
    }
}

fn setup_round(state: &mut WizardState, seed: u64) {
    let count = state.players.len();
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut deck = build_deck(state.rules.anniversary_cards);
    deck.shuffle(&mut rng);

    let first_seat = (state.dealer_idx + 1) % count;
    let mut hands = vec![Vec::with_capacity(usize::from(state.round_number)); count];
    for _ in 0..state.round_number {
        for offset in 0..count {
            let idx = (first_seat + offset) % count;
            let card = deck
                .pop()
                .expect("deck always holds round_number * player_count cards");
            hands[idx].push(card);
        }
    }

    let trump_card = deck.pop();
    state.deck = deck;
    state.hands = hands;
    state.trump_card = trump_card;
    state.trump_suit = None;
    state.trick_number = 1;
    state.bids = vec![None; count];
    state.tricks_won = vec![0; count];
    state.current_trick.clear();
    state.last_trick_winner = None;
    state.last_trick_summary = None;
    state.pending_juggler_pass = false;
    state.juggler_passes = vec![None; count];
    state.current_leader_idx = first_seat;

    let werewolf_holder = if state.rules.anniversary_cards && trump_card.is_some() {
        state
            .hands
            .iter()
            .position(|h| h.contains(&WizardCard::Werewolf))
    } else {
        None
    };

    if let Some(holder_idx) = werewolf_holder {
        state.phase = WizardPhase::WerewolfSwap;
        state.active_player_idx = holder_idx;
        return;
    }

    match trump_card {
        Some(WizardCard::Suit { suit, .. }) => {
            state.trump_suit = Some(suit);
            state.phase = WizardPhase::Bidding;
            state.active_player_idx = first_seat;
        }
        Some(WizardCard::Jester | WizardCard::Fairy | WizardCard::Bomb) | None => {
            state.trump_suit = None;
            state.phase = WizardPhase::Bidding;
            state.active_player_idx = first_seat;
        }
        Some(
            WizardCard::Wizard
            | WizardCard::Dragon
            | WizardCard::Juggler
            | WizardCard::Cloud
            | WizardCard::Shapeshifter
            | WizardCard::Werewolf,
        ) => {
            state.trump_suit = None;
            state.phase = WizardPhase::ChooseTrump;
            state.active_player_idx = state.dealer_idx;
        }
    }
}

fn apply_werewolf_swap(
    state: &mut WizardState,
    seat_idx: usize,
    action: WizardAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    if seat_idx != state.active_player_idx {
        return Err(GameActionError::NotYourTurn);
    }
    let WizardAction::WerewolfSwap { suit } = action else {
        return Err(GameActionError::InvalidPhase(
            "expected werewolf_swap during werewolf_swap phase".into(),
        ));
    };
    let ww_pos = state.hands[seat_idx]
        .iter()
        .position(|c| *c == WizardCard::Werewolf)
        .ok_or_else(|| GameActionError::RuleViolation("player does not hold Werewolf".into()))?;
    let flipped = state
        .trump_card
        .ok_or_else(|| GameActionError::InvalidPhase("no revealed trump card to swap".into()))?;

    state.hands[seat_idx][ww_pos] = flipped;
    state.trump_card = Some(WizardCard::Werewolf);
    state.trump_suit = suit;
    state.phase = WizardPhase::Bidding;
    state.active_player_idx = (state.dealer_idx + 1) % state.players.len();

    let name = &state.players[seat_idx].name;
    let trump_desc = suit
        .map(|s| format!("Trump is now {}.", s.label()))
        .unwrap_or_else(|| "No Trump this round.".to_owned());
    Ok(vec![GameEvent::public(
        format!(
            "{name} swapped Werewolf for {}! {trump_desc}",
            flipped.display_name()
        ),
        SfxCue::AbilityTrigger,
    )])
}

fn apply_choose_trump(
    state: &mut WizardState,
    seat_idx: usize,
    action: WizardAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    if seat_idx != state.active_player_idx {
        return Err(GameActionError::NotYourTurn);
    }
    let WizardAction::ChooseTrump { suit } = action else {
        return Err(GameActionError::InvalidPhase(
            "expected choose_trump during choose_trump phase".into(),
        ));
    };

    state.trump_suit = suit;
    state.phase = WizardPhase::Bidding;
    state.active_player_idx = (state.dealer_idx + 1) % state.players.len();

    let name = &state.players[seat_idx].name;
    let trump_desc = suit
        .map(|s| format!("{} as trump", s.label()))
        .unwrap_or_else(|| "No Trump".to_owned());
    Ok(vec![GameEvent::public(
        format!("{name} chose {trump_desc}."),
        SfxCue::AbilityTrigger,
    )])
}

fn apply_bid(
    state: &mut WizardState,
    seat_idx: usize,
    action: WizardAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    let WizardAction::PlaceBid { bid } = action else {
        return Err(GameActionError::InvalidPhase(
            "expected place_bid during bidding phase".into(),
        ));
    };

    if bid > state.round_number {
        return Err(GameActionError::RuleViolation(format!(
            "bid {bid} exceeds round number {}",
            state.round_number
        )));
    }

    if state.rules.hidden_bidding {
        if state.bids[seat_idx].is_some() {
            return Err(GameActionError::RuleViolation(
                "bid already locked in".into(),
            ));
        }
        state.bids[seat_idx] = Some(bid);
        let name = state.players[seat_idx].name.clone();
        let mut events = vec![GameEvent::public(
            format!("{name} locked in their bid."),
            SfxCue::BidLocked,
        )];

        if state.bids.iter().all(|b| b.is_some()) {
            let total: u8 = state.bids.iter().filter_map(|b| *b).sum();
            let first = (state.dealer_idx + 1) % state.players.len();
            state.phase = WizardPhase::Playing;
            state.active_player_idx = first;
            state.current_leader_idx = first;
            events.push(GameEvent::public(
                format!(
                    "All bids revealed! Total bids: {total} vs {} tricks.",
                    state.round_number
                ),
                SfxCue::CardFlip,
            ));
        }
        return Ok(events);
    }

    if seat_idx != state.active_player_idx {
        return Err(GameActionError::NotYourTurn);
    }
    if let Some(forbidden) = forbidden_bid_for_state(state)
        && bid == forbidden
    {
        return Err(GameActionError::RuleViolation(format!(
            "forbidden bid {forbidden}: total bids cannot equal {}",
            state.round_number
        )));
    }

    state.bids[seat_idx] = Some(bid);
    let name = state.players[seat_idx].name.clone();
    let mut events = vec![GameEvent::public(
        format!("{name} bid {bid}."),
        SfxCue::BidLocked,
    )];

    if state.bids.iter().all(|b| b.is_some()) {
        let first = (state.dealer_idx + 1) % state.players.len();
        let total: u8 = state.bids.iter().filter_map(|b| *b).sum();
        state.phase = WizardPhase::Playing;
        state.active_player_idx = first;
        state.current_leader_idx = first;
        events.push(GameEvent::public(
            format!(
                "Bidding complete ({total} / {} tricks). {} leads!",
                state.round_number, state.players[first].name
            ),
            SfxCue::CardDeal,
        ));
    } else {
        state.active_player_idx = (seat_idx + 1) % state.players.len();
    }

    Ok(events)
}

fn apply_play_card(
    state: &mut WizardState,
    seat_idx: usize,
    action: WizardAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    if seat_idx != state.active_player_idx {
        return Err(GameActionError::NotYourTurn);
    }
    let WizardAction::PlayCard {
        card_index,
        declared_suit,
        shapeshifter_as,
    } = action
    else {
        return Err(GameActionError::InvalidPhase(
            "expected play_card during playing phase".into(),
        ));
    };

    if card_index >= state.hands[seat_idx].len() {
        return Err(GameActionError::InvalidTarget(format!(
            "card index {card_index} out of bounds"
        )));
    }
    if !is_card_legal(&state.hands[seat_idx], card_index, &state.current_trick) {
        return Err(GameActionError::RuleViolation(
            "must follow the led suit when holding a card of that suit".into(),
        ));
    }

    let card = state.hands[seat_idx][card_index];
    let normalized_declared_suit = match card {
        WizardCard::Juggler | WizardCard::Cloud => Some(declared_suit.ok_or_else(|| {
            GameActionError::InvalidPayload(format!(
                "{} requires declared_suit",
                card.display_name()
            ))
        })?),
        _ => None,
    };
    let normalized_shapeshifter = match card {
        WizardCard::Shapeshifter => Some(shapeshifter_as.ok_or_else(|| {
            GameActionError::InvalidPayload(
                "shapeshifter requires shapeshifter_as ('wizard' or 'jester')".into(),
            )
        })?),
        _ => None,
    };

    let played_card = state.hands[seat_idx].remove(card_index);
    let played = PlayedCard {
        player_idx: seat_idx,
        card: played_card,
        declared_suit: normalized_declared_suit,
        shapeshifter_as: normalized_shapeshifter,
    };
    state.current_trick.push(played);

    let player_name = state.players[seat_idx].name.clone();
    let extra = match (normalized_declared_suit, normalized_shapeshifter) {
        (Some(s), _) => format!(" as {}", s.label()),
        (_, Some(ShapeshifterChoice::Wizard)) => " as Wizard".to_owned(),
        (_, Some(ShapeshifterChoice::Jester)) => " as Jester".to_owned(),
        _ => String::new(),
    };
    let mut events = vec![
        GameEvent::public(
            format!(
                "{player_name} played {}{extra}.",
                played_card.display_name()
            ),
            SfxCue::CardFlip,
        )
        .with_animation(platform_core::SceneAnimationHint::MoveCard {
            from: platform_core::SceneZone::Hand {
                player_id: state.players[seat_idx].id.clone(),
                slot: 0,
            },
            to: platform_core::SceneZone::Center,
            card_key: played_card.card_key(),
            face_up: true,
            count: 1,
        }),
    ];

    let count = state.players.len();
    if state.current_trick.len() < count {
        state.active_player_idx = (seat_idx + 1) % count;
        return Ok(events);
    }

    // Auto-resolve completed trick immediately.
    let outcome = determine_trick_winner(&state.current_trick, state.trump_suit);
    let winner_idx = outcome.would_be_winner_idx;
    let winner_id = state.players[winner_idx].id.clone();
    let winner_name = state.players[winner_idx].name.clone();
    let any_cards_left = state.hands.iter().any(|h| !h.is_empty());
    let cloud_triggered = outcome.has_cloud && !outcome.bombed;
    let juggler_triggered = outcome.has_juggler && any_cards_left;

    if !outcome.bombed {
        state.tricks_won[winner_idx] = state.tricks_won[winner_idx].saturating_add(1);
        state.last_trick_winner = Some(winner_id.clone());
    } else {
        state.last_trick_winner = None;
    }

    let summary_cards = project_trick_views(state, &state.current_trick);
    let trick_count = summary_cards.len().min(u8::MAX as usize) as u8;
    state.last_trick_summary = Some(TrickSummary {
        trick_number: state.trick_number,
        cards: summary_cards,
        winner_id: if outcome.bombed {
            None
        } else {
            Some(winner_id.clone())
        },
        next_leader_id: winner_id,
        next_leader_name: winner_name.clone(),
        bombed: outcome.bombed,
        cloud_triggered,
        juggler_triggered,
    });
    state.current_trick.clear();
    state.current_leader_idx = winner_idx;
    state.active_player_idx = winner_idx;
    state.pending_juggler_pass = juggler_triggered;

    if outcome.bombed {
        events.push(GameEvent::public(
            format!("BOMB! Trick destroyed — no point awarded. {winner_name} leads next."),
            SfxCue::Explosion,
        ));
    } else {
        events.push(
            GameEvent::public(
                format!("{winner_name} won trick {}!", state.trick_number),
                SfxCue::TrickWon,
            )
            .with_animation(platform_core::SceneAnimationHint::MoveCard {
                from: platform_core::SceneZone::Center,
                to: platform_core::SceneZone::Hand {
                    player_id: state.players[winner_idx].id.clone(),
                    slot: 0,
                },
                card_key: "back".to_owned(),
                face_up: false,
                count: trick_count,
            }),
        );
    }

    if cloud_triggered {
        state.phase = WizardPhase::CloudAdjust;
        state.active_player_idx = winner_idx;
        events.push(GameEvent::public(
            format!("CLOUD! {winner_name} must adjust their bid by +1 or -1."),
            SfxCue::AbilityTrigger,
        ));
    } else if juggler_triggered {
        state.phase = WizardPhase::JugglerPass;
        state.juggler_passes = vec![None; count];
        events.push(GameEvent::public(
            "JUGGLER! Every player with cards passes 1 card left.".to_owned(),
            SfxCue::CardSwap,
        ));
    } else if !any_cards_left {
        events.extend(finalize_round(state));
    } else {
        state.trick_number = state.trick_number.saturating_add(1);
    }

    Ok(events)
}

fn apply_cloud_adjust(
    state: &mut WizardState,
    seat_idx: usize,
    action: WizardAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    if seat_idx != state.active_player_idx {
        return Err(GameActionError::NotYourTurn);
    }
    let WizardAction::CloudAdjust { delta } = action else {
        return Err(GameActionError::InvalidPhase(
            "expected cloud_adjust during cloud_adjust phase".into(),
        ));
    };
    if delta != -1 && delta != 1 {
        return Err(GameActionError::RuleViolation(
            "cloud adjustment must be +1 or -1".into(),
        ));
    }
    let current = state.bids[seat_idx].unwrap_or(0);
    if delta == -1 && current == 0 {
        return Err(GameActionError::RuleViolation(
            "cannot adjust bid below 0".into(),
        ));
    }
    let updated = (i16::from(current) + i16::from(delta)) as u8;
    state.bids[seat_idx] = Some(updated);

    let name = state.players[seat_idx].name.clone();
    let sign = if delta > 0 { "+1" } else { "-1" };
    let mut events = vec![GameEvent::public(
        format!("{name} adjusted their bid by {sign} ({current} -> {updated})."),
        SfxCue::BidLocked,
    )];

    let count = state.players.len();
    let any_cards_left = state.hands.iter().any(|h| !h.is_empty());
    if state.pending_juggler_pass && any_cards_left {
        state.phase = WizardPhase::JugglerPass;
        state.juggler_passes = vec![None; count];
        events.push(GameEvent::public(
            "JUGGLER! Every player with cards passes 1 card left.".to_owned(),
            SfxCue::CardSwap,
        ));
    } else if !any_cards_left {
        events.extend(finalize_round(state));
    } else {
        state.phase = WizardPhase::Playing;
        state.active_player_idx = state.current_leader_idx;
        state.trick_number = state.trick_number.saturating_add(1);
    }

    Ok(events)
}

fn apply_juggler_pass(
    state: &mut WizardState,
    seat_idx: usize,
    action: WizardAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    let WizardAction::JugglerPass { card_index } = action else {
        return Err(GameActionError::InvalidPhase(
            "expected juggler_pass during juggler_pass phase".into(),
        ));
    };
    if state.hands[seat_idx].is_empty() {
        return Err(GameActionError::RuleViolation(
            "no cards left to pass".into(),
        ));
    }
    if state.juggler_passes[seat_idx].is_some() {
        return Err(GameActionError::RuleViolation(
            "already selected a card to pass".into(),
        ));
    }
    if card_index >= state.hands[seat_idx].len() {
        return Err(GameActionError::InvalidTarget(format!(
            "card index {card_index} out of bounds"
        )));
    }

    state.juggler_passes[seat_idx] = Some(card_index);
    let name = state.players[seat_idx].name.clone();
    let mut events = vec![GameEvent::public(
        format!("{name} selected a card to pass left."),
        SfxCue::ButtonTap,
    )];

    let all_submitted = state
        .hands
        .iter()
        .enumerate()
        .all(|(i, h)| h.is_empty() || state.juggler_passes[i].is_some());
    if !all_submitted {
        return Ok(events);
    }

    let count = state.players.len();
    let mut outgoing: Vec<Option<WizardCard>> = vec![None; count];
    for (idx, chosen) in state.juggler_passes.iter().enumerate() {
        if let Some(card_idx) = *chosen {
            outgoing[idx] = Some(state.hands[idx].remove(card_idx));
        }
    }

    for (src_idx, maybe_card) in outgoing.into_iter().enumerate() {
        if let Some(card) = maybe_card {
            let dst_idx = (src_idx + 1) % count;
            state.hands[dst_idx].push(card);
            let recipient = state.players[dst_idx].id.clone();
            let src_name = state.players[src_idx].name.clone();
            events.push(GameEvent::with_reveal(
                format!("{src_name} passed a card left."),
                SfxCue::CardSwap,
                PrivateRevealEvent {
                    recipient,
                    title: "Card Received (Juggler)".to_owned(),
                    subtitle: format!("Passed from {src_name}"),
                    cards: vec![RevealedCard {
                        card_key: card.card_key(),
                        label: card.label(),
                        sublabel: card.sublabel(),
                        accent_hex: card.accent_hex().to_owned(),
                        numeric_value: card.suit_and_rank().map(|(_, r)| r),
                        owner_id: None,
                        slot_index: None,
                    }],
                    reason: RevealReason::SecretInspect,
                },
            ));
        }
    }

    state.juggler_passes = vec![None; count];
    state.pending_juggler_pass = false;

    if state.hands.iter().all(|h| h.is_empty()) {
        events.extend(finalize_round(state));
    } else {
        state.phase = WizardPhase::Playing;
        state.active_player_idx = state.current_leader_idx;
        state.trick_number = state.trick_number.saturating_add(1);
    }

    Ok(events)
}

fn finalize_round(state: &mut WizardState) -> Vec<GameEvent> {
    let is_final = state.round_number >= state.total_rounds;
    let count = state.players.len();
    let mut results = Vec::with_capacity(count);

    for idx in 0..count {
        let bid = state.bids[idx].unwrap_or(0);
        let won = state.tricks_won[idx];
        let delta = calculate_round_score(bid, won);
        state.total_scores[idx] += delta;
        state.last_round_deltas[idx] = delta;

        results.push(PlayerRoundResult {
            player_id: state.players[idx].id.clone(),
            name: state.players[idx].name.clone(),
            bid,
            tricks_won: won,
            exact_hit: won == bid,
            round_delta: delta,
            new_total: state.total_scores[idx],
            is_winner: false,
        });
    }

    let max_score = state.total_scores.iter().copied().max().unwrap_or(0);
    let mut winner_ids = Vec::new();
    for (idx, result) in results.iter_mut().enumerate() {
        if state.total_scores[idx] == max_score {
            result.is_winner = true;
            winner_ids.push(state.players[idx].id.clone());
        }
    }

    state.last_round_summary = Some(RoundSummary {
        round_number: state.round_number,
        trump_suit: state.trump_suit,
        player_results: results,
    });

    if is_final {
        state.winner_ids = winner_ids;
        state.phase = WizardPhase::GameOver;
        let winners: Vec<&str> = state
            .players
            .iter()
            .filter(|p| state.winner_ids.contains(&p.id))
            .map(|p| p.name.as_str())
            .collect();
        vec![GameEvent::public(
            format!(
                "Game Over! Winner(s): {} with {max_score} pts!",
                winners.join(", ")
            ),
            SfxCue::Victory,
        )]
    } else {
        state.winner_ids.clear();
        state.phase = WizardPhase::RoundEnd;
        vec![GameEvent::public(
            format!(
                "Round {} complete! Ready for round {}.",
                state.round_number,
                state.round_number + 1
            ),
            SfxCue::RoundEnd,
        )]
    }
}

fn is_bids_hidden(state: &WizardState) -> bool {
    state.phase == WizardPhase::Bidding
        && state.rules.hidden_bidding
        && state.bids.iter().any(|b| b.is_none())
}

fn led_suit_flags(trick: &[PlayedCard]) -> (Option<WizardSuit>, bool) {
    match compute_led_suit(trick) {
        LedSuitState::Suit(suit) => (Some(suit), true),
        LedSuitState::NoConstraint | LedSuitState::Undecided => (None, false),
    }
}

fn project_trick_views(state: &WizardState, trick: &[PlayedCard]) -> Vec<PlayedCardView> {
    trick
        .iter()
        .map(|played| {
            let p = &state.players[played.player_idx];
            PlayedCardView {
                player_id: p.id.clone(),
                player_name: p.name.clone(),
                card: played.card,
                declared_suit: played.declared_suit,
                shapeshifter_as: played.shapeshifter_as,
            }
        })
        .collect()
}

fn build_seat_views(
    state: &WizardState,
    viewer_idx: Option<usize>,
    bids_hidden: bool,
) -> Vec<WizardSeatView> {
    state
        .players
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            let visible_bid = if bids_hidden && viewer_idx != Some(idx) {
                None
            } else {
                state.bids[idx]
            };
            WizardSeatView {
                id: p.id.clone(),
                name: p.name.clone(),
                avatar: p.avatar,
                is_bot: p.is_bot,
                is_dealer: idx == state.dealer_idx,
                hand_count: state.hands[idx].len(),
                current_bid: visible_bid,
                bid_locked: state.bids[idx].is_some(),
                tricks_won: state.tricks_won[idx],
                total_score: state.total_scores[idx],
                last_round_delta: state.last_round_deltas[idx],
                juggler_pass_locked: state.juggler_passes[idx].is_some(),
            }
        })
        .collect()
}

fn played_card_to_scene(
    card: WizardCard,
    declared_suit: Option<WizardSuit>,
    shapeshifter_as: Option<ShapeshifterChoice>,
    owner_id: Option<PlayerId>,
) -> SceneCard {
    let (sublabel, accent) = match card {
        WizardCard::Juggler => match declared_suit {
            Some(s) => (Some(format!("7.5 · {}", s.label())), s.accent_hex()),
            None => (card.sublabel(), card.accent_hex()),
        },
        WizardCard::Cloud => match declared_suit {
            Some(s) => (Some(format!("9.75 · {}", s.label())), s.accent_hex()),
            None => (card.sublabel(), card.accent_hex()),
        },
        WizardCard::Shapeshifter => match shapeshifter_as {
            Some(ShapeshifterChoice::Wizard) => (
                Some("AS WIZARD".to_owned()),
                WizardCard::Wizard.accent_hex(),
            ),
            Some(ShapeshifterChoice::Jester) => (
                Some("AS JESTER".to_owned()),
                WizardCard::Jester.accent_hex(),
            ),
            None => (card.sublabel(), card.accent_hex()),
        },
        _ => (card.sublabel(), card.accent_hex()),
    };
    SceneCard::face_up(card.card_key(), card.label(), sublabel, accent, owner_id)
}
