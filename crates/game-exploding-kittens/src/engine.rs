use crate::bot::bot_decide;
use crate::rules::{EkRules, GAME_ID, built_in_presets, rule_schema};
use crate::types::{
    EkAction, EkCardKind, EkPhase, EkPlayerView, EkRoundResult, EkRoundSummary, EkSeatView,
    EkTvView, PendingActionKind, PendingActionView, all_card_keys,
};
use platform_core::{
    GameActionError, GameDescriptor, GameEvent, GameModule, PlayerId, PlayerInfo,
    PrivateRevealEvent, RevealReason, RevealedCard, RuleValue, SceneCard, SceneSeat, SceneStanding,
    SeatCardLayout, SfxCue, TableSceneSpec,
};
use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use std::collections::{BTreeMap, BTreeSet};

/// Minimum and maximum seated players supported by Exploding Kittens (Base + Party Pack scaling).
pub const MIN_PLAYERS: usize = 2;
pub const MAX_PLAYERS: usize = 8;

/// Internal representation of a pending Nopeable action on the stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingAction {
    pub requester_idx: usize,
    pub requester_id: PlayerId,
    pub kind: PendingActionKind,
    pub played_cards: Vec<EkCardKind>,
    pub last_actor_idx: usize,
    pub last_actor_id: PlayerId,
    pub nope_count: u8,
}

/// Complete authoritative state for an Exploding Kittens match.
#[derive(Debug, Clone)]
pub struct EkState {
    pub rules: EkRules,
    pub players: Vec<PlayerInfo>,
    pub phase: EkPhase,
    pub round_number: u16,
    pub party_pack_active: bool,
    /// Draw pile where index `0` is the TOP card (next card drawn).
    pub deck: Vec<EkCardKind>,
    /// Public discard pile where the last element is the top discard card.
    pub discard: Vec<EkCardKind>,
    pub hands: Vec<Vec<EkCardKind>>,
    pub alive: Vec<bool>,
    /// Indices of eliminated players in order of elimination (first dead = index 0).
    pub elimination_order: Vec<usize>,
    pub start_player_idx: usize,
    pub active_player_idx: usize,
    /// Number of consecutive turns the active player must satisfy before play advances.
    pub turns_owed: u8,
    /// True while a Defused Exploding Kitten is waiting to be secretly inserted back into `deck`.
    pub pending_kitten: bool,
    pub pending_action: Option<PendingAction>,
    /// Alive players holding at least 1 Nope who have not yet acted/passed on the current stack top.
    pub awaiting_nope_players: Vec<PlayerId>,
    /// Index of the player who most recently defused a kitten during this round (cleared on next turn end).
    pub last_defused_idx: Option<usize>,
    pub rounds_won: Vec<u8>,
    pub round_defuses: Vec<u16>,
    pub round_winner_id: Option<PlayerId>,
    pub last_round_summary: Option<EkRoundSummary>,
    pub winner_ids: Vec<PlayerId>,
    pub rng: ChaCha8Rng,
    /// Private per-player `See the Future` knowledge (strictly for bot decisions; never projected!).
    pub bot_future_memory: BTreeMap<PlayerId, Vec<EkCardKind>>,
    /// Per-turn counters preventing bot loops.
    pub bot_actions_this_turn: u8,
    pub bot_shuffled_this_turn: bool,
    /// Cached eligible discard length while a 5-card combo is in `NopeWindow` or `Combo5Pick`.
    pub combo5_eligible_len: usize,
}

impl EkState {
    /// Returns the number of Exploding Kittens currently inside the draw deck.
    pub fn exploding_kittens_in_deck(&self) -> usize {
        let alive_count = self.alive.iter().filter(|&&a| a).count();
        alive_count
            .saturating_sub(1)
            .saturating_sub(usize::from(self.pending_kitten))
    }
}

/// Returns `true` when the match auto-scales from the 56-card Base deck to the Party Pack (6–8 players).
pub fn is_party_pack(player_count: usize) -> bool {
    player_count >= 6
}

/// Builds the deck components `(action_and_cat_cards, total_defuses, exploding_kittens_in_deck)`.
///
/// - `2..=5` players: Official 56-card Base deck (46 action/cat cards, 6 Defuse, 4 Kittens in box;
///   exactly `player_count - 1` Kittens are placed in the draw deck).
/// - `6..=8` players: Auto-scaled Party Pack (92 action/cat cards, `player_count + 2` Defuse so
///   2 remain in the deck after dealing 1 each, and `player_count - 1` Exploding Kittens).
pub fn build_deck_parts(player_count: usize) -> (Vec<EkCardKind>, usize, usize) {
    let multiplier = if is_party_pack(player_count) { 2 } else { 1 };
    let mut cards = Vec::with_capacity(46 * multiplier);

    for _ in 0..multiplier {
        cards.extend([EkCardKind::Attack; 4]);
        cards.extend([EkCardKind::Skip; 4]);
        cards.extend([EkCardKind::Favor; 4]);
        cards.extend([EkCardKind::Shuffle; 4]);
        cards.extend([EkCardKind::SeeFuture; 5]);
        cards.extend([EkCardKind::Nope; 5]);
        cards.extend([EkCardKind::CatTaco; 4]);
        cards.extend([EkCardKind::CatMelon; 4]);
        cards.extend([EkCardKind::CatPotato; 4]);
        cards.extend([EkCardKind::CatBeard; 4]);
        cards.extend([EkCardKind::CatRainbow; 4]);
    }

    let total_defuses = if is_party_pack(player_count) {
        player_count + 2
    } else {
        6
    };
    let kittens = player_count.saturating_sub(1);

    (cards, total_defuses, kittens)
}

/// Unit plugin implementing [`GameModule`] for Exploding Kittens.
#[derive(Debug, Default, Clone, Copy)]
pub struct ExplodingKittensGame;

impl GameModule for ExplodingKittensGame {
    type State = EkState;
    type Action = EkAction;
    type PlayerView = EkPlayerView;
    type TvView = EkTvView;

    fn descriptor(&self) -> GameDescriptor {
        GameDescriptor {
            id: GAME_ID.into(),
            name: "Exploding Kittens".into(),
            tagline: "Draw, defuse, Nope, and sabotage until only one survivor remains.".into(),
            min_players: MIN_PLAYERS,
            max_players: MAX_PLAYERS,
            rule_schema: rule_schema(),
            default_rules: EkRules::default().to_map(),
            built_in_presets: built_in_presets(),
            card_keys: all_card_keys(),
        }
    }

    fn validate_rules(&self, rules: &BTreeMap<String, RuleValue>) -> Result<(), String> {
        EkRules::from_map(rules).map(|_| ())
    }

    fn new_match(
        &self,
        players: &[PlayerInfo],
        rules: &BTreeMap<String, RuleValue>,
        seed: u64,
    ) -> Result<Self::State, String> {
        let count = players.len();
        if !(MIN_PLAYERS..=MAX_PLAYERS).contains(&count) {
            return Err(format!(
                "Exploding Kittens requires {MIN_PLAYERS}..={MAX_PLAYERS} players, got {count}"
            ));
        }
        let parsed_rules = EkRules::from_map(rules)?;
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let (deck, hands) = deal_round(count, parsed_rules.starting_hand_size, &mut rng);

        Ok(EkState {
            rules: parsed_rules,
            players: players.to_vec(),
            phase: EkPhase::PlayerTurn,
            round_number: 1,
            party_pack_active: is_party_pack(count),
            deck,
            discard: Vec::new(),
            hands,
            alive: vec![true; count],
            elimination_order: Vec::new(),
            start_player_idx: 0,
            active_player_idx: 0,
            turns_owed: 1,
            pending_kitten: false,
            pending_action: None,
            awaiting_nope_players: Vec::new(),
            last_defused_idx: None,
            rounds_won: vec![0; count],
            round_defuses: vec![0; count],
            round_winner_id: None,
            last_round_summary: None,
            winner_ids: Vec::new(),
            rng,
            bot_future_memory: BTreeMap::new(),
            bot_actions_this_turn: 0,
            bot_shuffled_this_turn: false,
            combo5_eligible_len: 0,
        })
    }

    fn apply_action(
        &self,
        state: &mut Self::State,
        player_id: &PlayerId,
        action: Self::Action,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        let Some(p_idx) = player_index(state, player_id) else {
            return Err(GameActionError::InvalidTarget("unknown player seat".into()));
        };
        if !state.alive[p_idx] {
            return Err(GameActionError::RuleViolation(
                "eliminated players cannot act".into(),
            ));
        }

        match state.phase.clone() {
            EkPhase::PlayerTurn => apply_player_turn_action(state, p_idx, action),
            EkPhase::NopeWindow => apply_nope_window_action(state, p_idx, action),
            EkPhase::FavorGiveCard {
                target_player,
                requester,
            } => apply_favor_give_card(state, p_idx, &target_player, &requester, action),
            EkPhase::DefuseInsert { player } => apply_defuse_insert(state, p_idx, &player, action),
            EkPhase::Combo3Guess {
                requester,
                target_player,
            } => apply_combo3_guess(state, p_idx, &requester, &target_player, action),
            EkPhase::Combo5Pick {
                requester,
                eligible_len,
            } => apply_combo5_pick(state, p_idx, &requester, eligible_len, action),
            EkPhase::RoundEnd => Err(GameActionError::InvalidPhase(
                "round has ended; start the next round".into(),
            )),
            EkPhase::GameOver => Err(GameActionError::InvalidPhase(
                "match is already over".into(),
            )),
        }
    }

    fn start_next_round(
        &self,
        state: &mut Self::State,
        seed: u64,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        if state.phase != EkPhase::RoundEnd {
            return Err(GameActionError::InvalidPhase(
                "can only start next round from round_end phase".into(),
            ));
        }
        let count = state.players.len();
        let next_starter = (state.start_player_idx + 1) % count;
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let (deck, hands) = deal_round(count, state.rules.starting_hand_size, &mut rng);

        state.round_number = state.round_number.saturating_add(1);
        state.deck = deck;
        state.discard.clear();
        state.hands = hands;
        state.alive = vec![true; count];
        state.elimination_order.clear();
        state.start_player_idx = next_starter;
        state.active_player_idx = next_starter;
        state.turns_owed = 1;
        state.pending_kitten = false;
        state.pending_action = None;
        state.awaiting_nope_players.clear();
        state.last_defused_idx = None;
        state.round_defuses = vec![0; count];
        state.round_winner_id = None;
        state.phase = EkPhase::PlayerTurn;
        state.rng = rng;
        state.bot_future_memory.clear();
        state.bot_actions_this_turn = 0;
        state.bot_shuffled_this_turn = false;
        state.combo5_eligible_len = 0;

        let starter_name = &state.players[next_starter].name;
        Ok(vec![GameEvent::public(
            format!(
                "Round {} begins! {starter_name} goes first.",
                state.round_number
            ),
            SfxCue::CardDeal,
        )])
    }

    fn project_for_player(
        &self,
        state: &Self::State,
        viewer: Option<&PlayerId>,
    ) -> Self::PlayerView {
        let viewer_idx = viewer.and_then(|v| player_index(state, v));
        let viewer_alive = viewer_idx.is_some_and(|i| state.alive[i]);
        let mut your_hand = viewer_idx
            .map(|i| state.hands[i].clone())
            .unwrap_or_default();
        your_hand.sort_by_key(|c| c.sort_order());

        let in_nope_window = matches!(state.phase, EkPhase::NopeWindow);
        let awaiting_this_viewer =
            in_nope_window && viewer.is_some_and(|v| state.awaiting_nope_players.contains(v));
        let can_nope = awaiting_this_viewer && your_hand.contains(&EkCardKind::Nope);
        let can_pass_nope = awaiting_this_viewer;

        let (pending_view, nope_prompt_summary, nope_count) = build_nope_projection(state);

        EkPlayerView {
            phase: state.phase.clone(),
            round_number: state.round_number,
            rules: state.rules.clone(),
            deck_count: state.deck.len(),
            discard_top: state.discard.last().copied(),
            discard_count: state.discard.len(),
            discard_list: state.discard.clone(),
            combo5_eligible_len: current_combo5_eligible_len(state),
            active_player_id: state.players[state.active_player_idx].id.clone(),
            turns_owed: state.turns_owed,
            party_pack_active: state.party_pack_active,
            exploding_kittens_in_deck: state.exploding_kittens_in_deck(),
            viewer_id: viewer.cloned(),
            viewer_alive,
            your_hand,
            can_nope,
            can_pass_nope,
            awaiting_nope_players: state.awaiting_nope_players.clone(),
            nope_prompt_summary,
            nope_count,
            pending_action: pending_view,
            players: build_seat_views(state),
            round_winner_id: state.round_winner_id.clone(),
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_for_tv(&self, state: &Self::State) -> Self::TvView {
        let (pending_view, nope_prompt_summary, nope_count) = build_nope_projection(state);

        EkTvView {
            phase: state.phase.clone(),
            round_number: state.round_number,
            rules: state.rules.clone(),
            deck_count: state.deck.len(),
            discard_top: state.discard.last().copied(),
            discard_count: state.discard.len(),
            discard_list: state.discard.clone(),
            combo5_eligible_len: current_combo5_eligible_len(state),
            active_player_id: state.players[state.active_player_idx].id.clone(),
            turns_owed: state.turns_owed,
            party_pack_active: state.party_pack_active,
            exploding_kittens_in_deck: state.exploding_kittens_in_deck(),
            awaiting_nope_players: state.awaiting_nope_players.clone(),
            nope_prompt_summary,
            nope_count,
            pending_action: pending_view,
            players: build_seat_views(state),
            round_winner_id: state.round_winner_id.clone(),
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_table_scene(&self, state: &Self::State) -> TableSceneSpec {
        let (phase_label, banner_text, banner_accent_hex, center_cards) = build_scene_chrome(state);

        let discard_top = state
            .discard
            .last()
            .copied()
            .map(|c| ek_scene_card(c, None));

        let seats: Vec<platform_core::SceneSeat> = state
            .players
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let alive = state.alive[idx];
                let is_active = match &state.phase {
                    EkPhase::PlayerTurn => idx == state.active_player_idx,
                    EkPhase::NopeWindow => state.awaiting_nope_players.contains(&p.id),
                    EkPhase::FavorGiveCard { target_player, .. } => target_player == &p.id,
                    EkPhase::DefuseInsert { player } => player == &p.id,
                    EkPhase::Combo3Guess { requester, .. } => requester == &p.id,
                    EkPhase::Combo5Pick { requester, .. } => requester == &p.id,
                    EkPhase::RoundEnd | EkPhase::GameOver => false,
                };
                let is_highlighted = match &state.phase {
                    EkPhase::NopeWindow => state
                        .pending_action
                        .as_ref()
                        .is_some_and(|pa| pa.last_actor_idx == idx || pa.requester_idx == idx),
                    EkPhase::DefuseInsert { player } => player == &p.id,
                    _ => state.last_defused_idx == Some(idx),
                };

                let status_badge = if !alive {
                    Some("ELIMINATED".to_owned())
                } else if matches!(&state.phase, EkPhase::DefuseInsert { player } if player == &p.id)
                {
                    Some("DEFUSED".to_owned())
                } else if matches!(state.phase, EkPhase::NopeWindow)
                    && let Some(pa) = &state.pending_action
                    && pa.last_actor_idx == idx
                    && pa.nope_count > 0
                {
                    Some(if pa.nope_count % 2 == 1 {
                        "NOPE!".to_owned()
                    } else {
                        "YUP!".to_owned()
                    })
                } else if matches!(state.phase, EkPhase::NopeWindow)
                    && state.awaiting_nope_players.contains(&p.id)
                {
                    Some("NOPE?".to_owned())
                } else if state.last_defused_idx == Some(idx) {
                    Some("DEFUSED".to_owned())
                } else if state.rules.rounds_to_win > 1 && state.rounds_won[idx] > 0 {
                    Some(format!("{}W", state.rounds_won[idx]))
                } else {
                    None
                };

                let cards = if alive {
                    (0..state.hands[idx].len().min(10))
                        .map(|_| SceneCard::face_down(Some(p.id.clone())))
                        .collect()
                } else {
                    Vec::new()
                };

                let score_label = if state.rules.rounds_to_win > 1 {
                    format!("{} / {} W", state.rounds_won[idx], state.rules.rounds_to_win)
                } else if !alive {
                    "OUT".to_owned()
                } else {
                    format!("{} cards", state.hands[idx].len())
                };

                SceneSeat {
                    player_id: p.id.clone(),
                    name: p.name.clone(),
                    avatar: p.avatar,
                    is_bot: p.is_bot,
                    connected: p.connected,
                    is_active,
                    is_highlighted,
                    status_badge,
                    score_label,
                    layout: SeatCardLayout::Fan,
                    cards,
                }
            })
            .collect();

        let standings = build_standings(state);
        let deck_label = if state.party_pack_active {
            "Party Pack"
        } else {
            "Base 56"
        };
        let rule_summary = format!(
            "{deck_label} | Stack Attack: {} | Combos: {} | Hand: {} | First to {}",
            if state.rules.attack_stacking {
                "On"
            } else {
                "Off"
            },
            if state.rules.combos_enabled {
                "On"
            } else {
                "Off"
            },
            state.rules.starting_hand_size,
            state.rules.rounds_to_win
        );

        let current_player_id = seats
            .iter()
            .find(|s| s.is_active)
            .map(|s| s.player_id.clone());
        let next_player_id = current_player_id.as_ref().and_then(|curr| {
            let idx = seats.iter().position(|s| &s.player_id == curr)?;
            (seats.len() >= 2).then(|| {
                (1..seats.len())
                    .map(|offset| &seats[(idx + offset) % seats.len()])
                    .find(|s| s.status_badge.as_deref() != Some("ELIMINATED"))
                    .unwrap_or(&seats[(idx + 1) % seats.len()])
                    .player_id
                    .clone()
            })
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
        let show_podium = matches!(state.phase, EkPhase::RoundEnd | EkPhase::GameOver);
        let kittens_left = state.exploding_kittens_in_deck();
        let deck_len = state.deck.len();
        let odds_pct = if deck_len > 0 {
            ((kittens_left as f32 / deck_len as f32) * 100.0).round() as u8
        } else {
            0
        };
        let stage_mode = if show_podium {
            platform_core::StageMode::RoundPodium
        } else if matches!(
            state.phase,
            EkPhase::DefuseInsert { .. } | EkPhase::NopeWindow
        ) {
            platform_core::StageMode::HazardShowdown
        } else if matches!(
            state.phase,
            EkPhase::FavorGiveCard { .. } | EkPhase::Combo3Guess { .. }
        ) {
            platform_core::StageMode::DuelFocus
        } else {
            platform_core::StageMode::TableRing
        };
        let tension_level = match state.phase {
            EkPhase::DefuseInsert { .. } => 100,
            EkPhase::NopeWindow => 88,
            _ => (22u8.saturating_add(odds_pct.saturating_mul(2))).min(92),
        };
        let secondary_player_id = match &state.phase {
            EkPhase::FavorGiveCard { requester, .. } => Some(requester.clone()),
            EkPhase::Combo3Guess { target_player, .. } => Some(target_player.clone()),
            _ => None,
        };
        let prompt_detail = if !show_podium && deck_len > 0 {
            Some(format!(
                "{kittens_left} Kitten{} in {deck_len} ({odds_pct}%)",
                if kittens_left == 1 { "" } else { "s" }
            ))
        } else {
            None
        };
        TableSceneSpec {
            game_id: GAME_ID.to_owned(),
            game_title: "Exploding Kittens".to_owned(),
            phase_label,
            banner_text,
            banner_accent_hex,
            round_label: format!("Round {}", state.round_number),
            deck_count: deck_len,
            deck_back_key: "back".to_owned(),
            discard_top,
            discard_count: state.discard.len(),
            center_cards,
            seats,
            standings,
            show_podium,
            can_next_round: state.phase == EkPhase::RoundEnd,
            match_over: state.phase == EkPhase::GameOver,
            rule_summary,
            current_player_id: current_player_id.clone(),
            next_player_id,
            turn_direction: platform_core::TurnDirection::Clockwise,
            stage_mode,
            tension_level,
            focus_player_id: current_player_id,
            secondary_player_id,
            prompt_title: if kittens_left > 0 && !show_podium {
                Some(format!("{odds_pct}% BOOM"))
            } else {
                None
            },
            prompt_detail,
            show_direction_ring: false,
            ..TableSceneSpec::default()
        }
    }

    fn is_match_over(&self, state: &Self::State) -> bool {
        state.phase == EkPhase::GameOver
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

/// Deals one round guaranteeing each player gets 1 Defuse + `starting_hand_size - 1` safe cards,
/// and the remaining deck contains `extra_defuses` + `player_count - 1` Exploding Kittens.
fn deal_round(
    player_count: usize,
    starting_hand_size: u8,
    rng: &mut ChaCha8Rng,
) -> (Vec<EkCardKind>, Vec<Vec<EkCardKind>>) {
    let (mut pool, total_defuses, kittens) = build_deck_parts(player_count);
    pool.shuffle(rng);

    let extra_cards_per_player = usize::from(starting_hand_size.saturating_sub(1));
    let mut hands = Vec::with_capacity(player_count);
    for _ in 0..player_count {
        let mut hand = Vec::with_capacity(usize::from(starting_hand_size));
        hand.push(EkCardKind::Defuse);
        for _ in 0..extra_cards_per_player {
            let card = pool
                .pop()
                .expect("deck pool must always hold enough starting hand cards");
            hand.push(card);
        }
        hands.push(hand);
    }

    let extra_defuses = total_defuses
        .checked_sub(player_count)
        .expect("deck always contains at least 1 Defuse per player");
    pool.extend(std::iter::repeat_n(EkCardKind::Defuse, extra_defuses));
    pool.extend(std::iter::repeat_n(EkCardKind::ExplodingKitten, kittens));
    pool.shuffle(rng);

    (pool, hands)
}

pub(crate) fn player_index(state: &EkState, player_id: &PlayerId) -> Option<usize> {
    state.players.iter().position(|p| &p.id == player_id)
}

pub(crate) fn next_alive_index(state: &EkState, from_idx: usize) -> Option<usize> {
    let count = state.players.len();
    for offset in 1..=count {
        let idx = (from_idx + offset) % count;
        if idx != from_idx && state.alive[idx] {
            return Some(idx);
        }
    }
    None
}

fn alive_indices(state: &EkState) -> Vec<usize> {
    state
        .alive
        .iter()
        .enumerate()
        .filter_map(|(i, &a)| a.then_some(i))
        .collect()
}

fn remove_one_card(hand: &mut Vec<EkCardKind>, card: EkCardKind) -> bool {
    if let Some(pos) = hand.iter().position(|&c| c == card) {
        hand.remove(pos);
        true
    } else {
        false
    }
}

fn remove_cards(hand: &mut Vec<EkCardKind>, cards: &[EkCardKind]) -> Result<(), GameActionError> {
    let mut required: BTreeMap<EkCardKind, usize> = BTreeMap::new();
    for &c in cards {
        *required.entry(c).or_default() += 1;
    }
    let mut available: BTreeMap<EkCardKind, usize> = BTreeMap::new();
    for &c in hand.iter() {
        *available.entry(c).or_default() += 1;
    }
    for (card, need) in required {
        let have = available.get(&card).copied().unwrap_or(0);
        if have < need {
            return Err(GameActionError::RuleViolation(format!(
                "you do not hold {need}x {}",
                card.label()
            )));
        }
    }
    for &c in cards {
        let removed = remove_one_card(hand, c);
        debug_assert!(removed);
    }
    Ok(())
}

fn apply_player_turn_action(
    state: &mut EkState,
    p_idx: usize,
    action: EkAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    if p_idx != state.active_player_idx {
        return Err(GameActionError::NotYourTurn);
    }

    match action {
        EkAction::PlayCard { card } => {
            if !card.is_single_action() {
                return Err(GameActionError::RuleViolation(format!(
                    "{} cannot be played with play_card",
                    card.label()
                )));
            }
            if !remove_one_card(&mut state.hands[p_idx], card) {
                return Err(GameActionError::RuleViolation(format!(
                    "you do not have a {} card",
                    card.label()
                )));
            }
            state.discard.push(card);
            state.bot_actions_this_turn = state.bot_actions_this_turn.saturating_add(1);

            let kind = match card {
                EkCardKind::Attack => PendingActionKind::Attack,
                EkCardKind::Skip => PendingActionKind::Skip,
                EkCardKind::Shuffle => PendingActionKind::Shuffle,
                EkCardKind::SeeFuture => PendingActionKind::SeeFuture,
                _ => unreachable!("guarded by is_single_action"),
            };

            Ok(begin_nope_window_or_resolve(state, p_idx, kind, vec![card]))
        }
        EkAction::PlayFavor { target_player } => {
            let target_idx = validate_steal_target(state, p_idx, &target_player, true)?;
            if !remove_one_card(&mut state.hands[p_idx], EkCardKind::Favor) {
                return Err(GameActionError::RuleViolation(
                    "you do not have a Favor card".into(),
                ));
            }
            state.discard.push(EkCardKind::Favor);
            state.bot_actions_this_turn = state.bot_actions_this_turn.saturating_add(1);

            let kind = PendingActionKind::Favor {
                target_player: state.players[target_idx].id.clone(),
            };
            Ok(begin_nope_window_or_resolve(
                state,
                p_idx,
                kind,
                vec![EkCardKind::Favor],
            ))
        }
        EkAction::PlayCombo {
            cards,
            target_player,
            named_card,
            discard_index,
        } => {
            if !state.rules.combos_enabled {
                return Err(GameActionError::RuleViolation(
                    "combos are disabled by room rules".into(),
                ));
            }
            if cards.contains(&EkCardKind::ExplodingKitten) {
                return Err(GameActionError::RuleViolation(
                    "Exploding Kitten cannot be used in a combo".into(),
                ));
            }

            let kind = match cards.len() {
                2 => {
                    if cards[0] != cards[1] {
                        return Err(GameActionError::InvalidPayload(
                            "2-card combo requires 2 matching cards".into(),
                        ));
                    }
                    let target = target_player.ok_or_else(|| {
                        GameActionError::InvalidPayload(
                            "2-card combo requires target_player".into(),
                        )
                    })?;
                    let target_idx = validate_steal_target(state, p_idx, &target, true)?;
                    PendingActionKind::Combo2 {
                        target_player: state.players[target_idx].id.clone(),
                    }
                }
                3 => {
                    if cards[0] != cards[1] || cards[1] != cards[2] {
                        return Err(GameActionError::InvalidPayload(
                            "3-card combo requires 3 matching cards".into(),
                        ));
                    }
                    let target = target_player.ok_or_else(|| {
                        GameActionError::InvalidPayload(
                            "3-card combo requires target_player".into(),
                        )
                    })?;
                    let target_idx = validate_steal_target(state, p_idx, &target, true)?;
                    if named_card == Some(EkCardKind::ExplodingKitten) {
                        return Err(GameActionError::RuleViolation(
                            "cannot ask for Exploding Kitten".into(),
                        ));
                    }
                    PendingActionKind::Combo3 {
                        target_player: state.players[target_idx].id.clone(),
                        named_card,
                    }
                }
                5 => {
                    let unique: BTreeSet<EkCardKind> = cards.iter().copied().collect();
                    if unique.len() != 5 {
                        return Err(GameActionError::InvalidPayload(
                            "5-card combo requires 5 different cards".into(),
                        ));
                    }
                    if state.discard.is_empty() {
                        return Err(GameActionError::RuleViolation(
                            "discard pile is empty; nothing to reclaim".into(),
                        ));
                    }
                    let eligible_len = state.discard.len();
                    if let Some(idx) = discard_index
                        && idx >= eligible_len
                    {
                        return Err(GameActionError::InvalidTarget(format!(
                            "discard_index {idx} out of bounds (eligible: 0..{eligible_len})"
                        )));
                    }
                    PendingActionKind::Combo5 {
                        eligible_len,
                        discard_index,
                    }
                }
                other => {
                    return Err(GameActionError::InvalidPayload(format!(
                        "combos must have 2, 3, or 5 cards, got {other}"
                    )));
                }
            };

            remove_cards(&mut state.hands[p_idx], &cards)?;
            state.combo5_eligible_len =
                if let PendingActionKind::Combo5 { eligible_len, .. } = &kind {
                    *eligible_len
                } else {
                    0
                };
            state.discard.extend_from_slice(&cards);
            state.bot_actions_this_turn = state.bot_actions_this_turn.saturating_add(1);

            Ok(begin_nope_window_or_resolve(state, p_idx, kind, cards))
        }
        EkAction::DrawCard => Ok(apply_draw_card(state, p_idx)),
        _ => Err(GameActionError::InvalidPhase(
            "action not allowed during player_turn".into(),
        )),
    }
}

fn validate_steal_target(
    state: &EkState,
    actor_idx: usize,
    target_id: &PlayerId,
    require_non_empty: bool,
) -> Result<usize, GameActionError> {
    let target_idx = player_index(state, target_id)
        .ok_or_else(|| GameActionError::InvalidTarget("unknown target player".into()))?;
    if target_idx == actor_idx {
        return Err(GameActionError::InvalidTarget(
            "cannot target yourself".into(),
        ));
    }
    if !state.alive[target_idx] {
        return Err(GameActionError::InvalidTarget(
            "cannot target an eliminated player".into(),
        ));
    }
    if require_non_empty && state.hands[target_idx].is_empty() {
        return Err(GameActionError::InvalidTarget(
            "target player has no cards".into(),
        ));
    }
    Ok(target_idx)
}

fn collect_awaiting_nope_players(state: &EkState, exclude_idx: usize) -> Vec<PlayerId> {
    state
        .players
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            *i != exclude_idx && state.alive[*i] && state.hands[*i].contains(&EkCardKind::Nope)
        })
        .map(|(_, p)| p.id.clone())
        .collect()
}

fn begin_nope_window_or_resolve(
    state: &mut EkState,
    requester_idx: usize,
    kind: PendingActionKind,
    played_cards: Vec<EkCardKind>,
) -> Vec<GameEvent> {
    let requester_id = state.players[requester_idx].id.clone();
    let requester_name = state.players[requester_idx].name.clone();
    let awaiting = collect_awaiting_nope_players(state, requester_idx);
    let label = kind.short_label();
    let pending = PendingAction {
        requester_idx,
        requester_id: requester_id.clone(),
        kind,
        played_cards,
        last_actor_idx: requester_idx,
        last_actor_id: requester_id,
        nope_count: 0,
    };

    if awaiting.is_empty() {
        let top_key = pending
            .played_cards
            .last()
            .map(|c| c.as_key().to_owned())
            .unwrap_or_else(|| "back".to_owned());
        let played_count = pending.played_cards.len().min(u8::MAX as usize) as u8;
        let mut events = vec![
            GameEvent::public(
                format!("{requester_name} played {label}."),
                SfxCue::AbilityTrigger,
            )
            .with_animation(platform_core::SceneAnimationHint::MoveCard {
                from: platform_core::SceneZone::Hand {
                    player_id: pending.requester_id.clone(),
                    slot: 0,
                },
                to: platform_core::SceneZone::Discard,
                card_key: top_key,
                face_up: true,
                count: played_count,
            }),
        ];
        events.extend(resolve_pending_action(state, pending));
        return events;
    }

    let prompt = format_nope_prompt(state, &pending);
    state.pending_action = Some(pending);
    state.awaiting_nope_players = awaiting;
    state.phase = EkPhase::NopeWindow;

    vec![GameEvent::public(prompt, SfxCue::AbilityTrigger)]
}

fn apply_nope_window_action(
    state: &mut EkState,
    p_idx: usize,
    action: EkAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    let player_id = state.players[p_idx].id.clone();
    if !state.awaiting_nope_players.contains(&player_id) {
        return Err(GameActionError::NotYourTurn);
    }

    match action {
        EkAction::PlayNope => {
            if !remove_one_card(&mut state.hands[p_idx], EkCardKind::Nope) {
                return Err(GameActionError::RuleViolation(
                    "you do not have a Nope card".into(),
                ));
            }
            state.discard.push(EkCardKind::Nope);

            let pending = state
                .pending_action
                .as_mut()
                .ok_or_else(|| GameActionError::InvalidPhase("no pending action to Nope".into()))?;
            pending.nope_count = pending.nope_count.saturating_add(1);
            pending.last_actor_idx = p_idx;
            pending.last_actor_id = player_id;

            let word = if pending.nope_count % 2 == 1 {
                "NOPE!"
            } else {
                "YUP!"
            };
            let actor_name = state.players[p_idx].name.clone();
            let action_label = pending.kind.short_label();
            let req_name = state.players[pending.requester_idx].name.clone();

            let mut events = vec![GameEvent::public(
                format!("{actor_name} slammed {word} on {req_name}'s {action_label}!"),
                SfxCue::NopeInterrupt,
            )];

            let next_awaiting = collect_awaiting_nope_players(state, p_idx);
            if next_awaiting.is_empty() {
                events.extend(finalize_nope_window(state));
            } else {
                state.awaiting_nope_players = next_awaiting;
            }
            Ok(events)
        }
        EkAction::PassNope => {
            state.awaiting_nope_players.retain(|id| id != &player_id);
            if state.awaiting_nope_players.is_empty() {
                Ok(finalize_nope_window(state))
            } else {
                Ok(Vec::new())
            }
        }
        _ => Err(GameActionError::InvalidPhase(
            "only play_nope or pass_nope are allowed during nope_window".into(),
        )),
    }
}

fn finalize_nope_window(state: &mut EkState) -> Vec<GameEvent> {
    let Some(pending) = state.pending_action.take() else {
        state.phase = EkPhase::PlayerTurn;
        state.awaiting_nope_players.clear();
        return Vec::new();
    };
    state.awaiting_nope_players.clear();
    state.phase = EkPhase::PlayerTurn;

    if pending.nope_count % 2 == 1 {
        let req_name = &state.players[pending.requester_idx].name;
        let label = pending.kind.short_label();
        state.combo5_eligible_len = 0;
        return vec![GameEvent::public(
            format!("{req_name}'s {label} was NOPE'd and cancelled!"),
            SfxCue::Penalty,
        )];
    }

    resolve_pending_action(state, pending)
}

fn resolve_pending_action(state: &mut EkState, pending: PendingAction) -> Vec<GameEvent> {
    let req_idx = pending.requester_idx;
    let req_id = pending.requester_id.clone();
    let req_name = state.players[req_idx].name.clone();

    match pending.kind {
        PendingActionKind::Attack => {
            let next_turns = if state.rules.attack_stacking && state.turns_owed > 1 {
                state.turns_owed.saturating_add(2)
            } else {
                2
            };
            state.combo5_eligible_len = 0;
            state.last_defused_idx = None;
            if let Some(next_idx) = next_alive_index(state, req_idx) {
                state.active_player_idx = next_idx;
                state.turns_owed = next_turns;
                state.bot_actions_this_turn = 0;
                state.bot_shuffled_this_turn = false;
                let next_name = &state.players[next_idx].name;
                vec![GameEvent::public(
                    format!("{req_name} attacked! {next_name} owes {next_turns} turns."),
                    SfxCue::SkipReverse,
                )]
            } else {
                finish_round(state, req_idx)
            }
        }
        PendingActionKind::Skip => {
            state.combo5_eligible_len = 0;
            state.turns_owed = state.turns_owed.saturating_sub(1);
            if state.turns_owed == 0 {
                let mut events = vec![GameEvent::public(
                    format!("{req_name} skipped their turn."),
                    SfxCue::SkipReverse,
                )];
                events.extend(advance_to_next_player(state));
                events
            } else {
                vec![GameEvent::public(
                    format!(
                        "{req_name} skipped 1 turn ({} left to owe).",
                        state.turns_owed
                    ),
                    SfxCue::SkipReverse,
                )]
            }
        }
        PendingActionKind::Favor { target_player } => {
            state.combo5_eligible_len = 0;
            let Some(target_idx) = player_index(state, &target_player) else {
                return Vec::new();
            };
            let target_name = &state.players[target_idx].name;
            if !state.alive[target_idx] || state.hands[target_idx].is_empty() {
                return vec![GameEvent::public(
                    format!("{target_name} has no cards left to give {req_name}!"),
                    SfxCue::ButtonTap,
                )];
            }
            state.phase = EkPhase::FavorGiveCard {
                target_player,
                requester: req_id,
            };
            vec![GameEvent::public(
                format!("{target_name} must give 1 card to {req_name}!"),
                SfxCue::AbilityTrigger,
            )]
        }
        PendingActionKind::Shuffle => {
            state.combo5_eligible_len = 0;
            state.deck.shuffle(&mut state.rng);
            state.bot_future_memory.clear();
            state.bot_shuffled_this_turn = true;
            vec![GameEvent::public(
                format!("{req_name} shuffled the draw deck."),
                SfxCue::CardSwap,
            )]
        }
        PendingActionKind::SeeFuture => {
            state.combo5_eligible_len = 0;
            let top_cards: Vec<EkCardKind> = state.deck.iter().copied().take(3).collect();
            state
                .bot_future_memory
                .insert(req_id.clone(), top_cards.clone());
            let reveal_cards = top_cards
                .iter()
                .enumerate()
                .map(|(i, &card)| RevealedCard {
                    card_key: card.as_key().to_owned(),
                    label: card.label().to_owned(),
                    sublabel: Some(match i {
                        0 => "1st (NEXT)".to_owned(),
                        1 => "2nd".to_owned(),
                        _ => "3rd".to_owned(),
                    }),
                    accent_hex: card.accent_hex().to_owned(),
                    numeric_value: None,
                    owner_id: None,
                    slot_index: Some(i),
                })
                .collect();
            let count = top_cards.len();
            vec![GameEvent::with_reveal(
                format!("{req_name} peeked at the top {count} card(s) of the deck."),
                SfxCue::CardFlip,
                PrivateRevealEvent {
                    recipient: req_id,
                    title: "See the Future".to_owned(),
                    subtitle: "Top cards of the draw deck (left = next draw)".to_owned(),
                    cards: reveal_cards,
                    reason: RevealReason::SeeFuture,
                },
            )]
        }
        PendingActionKind::Combo2 { target_player } => {
            state.combo5_eligible_len = 0;
            let Some(target_idx) = player_index(state, &target_player) else {
                return Vec::new();
            };
            let target_name = state.players[target_idx].name.clone();
            if !state.alive[target_idx] || state.hands[target_idx].is_empty() {
                return vec![GameEvent::public(
                    format!("{target_name} has no cards left to steal!"),
                    SfxCue::ButtonTap,
                )];
            }
            let steal_pos = state.rng.random_range(0..state.hands[target_idx].len());
            let stolen = state.hands[target_idx].remove(steal_pos);
            state.hands[req_idx].push(stolen);

            vec![GameEvent::with_reveal(
                format!("{req_name} stole a random card from {target_name}!"),
                SfxCue::CardSwap,
                single_card_reveal(
                    req_id,
                    "2-Card Combo Steal",
                    &format!("Stolen from {target_name}"),
                    stolen,
                    target_player,
                ),
            )]
        }
        PendingActionKind::Combo3 {
            target_player,
            named_card,
        } => {
            state.combo5_eligible_len = 0;
            let Some(target_idx) = player_index(state, &target_player) else {
                return Vec::new();
            };
            let target_name = state.players[target_idx].name.clone();
            if !state.alive[target_idx] || state.hands[target_idx].is_empty() {
                return vec![GameEvent::public(
                    format!("{target_name} has no cards left to steal!"),
                    SfxCue::ButtonTap,
                )];
            }
            if let Some(card) = named_card {
                execute_combo3_steal(state, req_idx, target_idx, card)
            } else {
                state.phase = EkPhase::Combo3Guess {
                    requester: req_id,
                    target_player,
                };
                vec![GameEvent::public(
                    format!("{req_name} is naming a card to steal from {target_name}!"),
                    SfxCue::AbilityTrigger,
                )]
            }
        }
        PendingActionKind::Combo5 {
            eligible_len,
            discard_index,
        } => {
            let safe_len = eligible_len.min(state.discard.len());
            if safe_len == 0 {
                state.combo5_eligible_len = 0;
                return vec![GameEvent::public(
                    "No eligible cards remain in the discard pile.".to_owned(),
                    SfxCue::ButtonTap,
                )];
            }
            if let Some(idx) = discard_index
                && idx < safe_len
            {
                state.combo5_eligible_len = 0;
                let picked = state.discard.remove(idx);
                state.hands[req_idx].push(picked);
                vec![GameEvent::public(
                    format!(
                        "{req_name} reclaimed {} from the discard pile!",
                        picked.label()
                    ),
                    SfxCue::CardSwap,
                )]
            } else {
                state.combo5_eligible_len = safe_len;
                state.phase = EkPhase::Combo5Pick {
                    requester: req_id,
                    eligible_len: safe_len,
                };
                vec![GameEvent::public(
                    format!("{req_name} is picking a card from the discard pile!"),
                    SfxCue::AbilityTrigger,
                )]
            }
        }
    }
}

fn execute_combo3_steal(
    state: &mut EkState,
    req_idx: usize,
    target_idx: usize,
    named_card: EkCardKind,
) -> Vec<GameEvent> {
    let req_name = state.players[req_idx].name.clone();
    let target_name = state.players[target_idx].name.clone();

    if remove_one_card(&mut state.hands[target_idx], named_card) {
        state.hands[req_idx].push(named_card);
        vec![GameEvent::public(
            format!(
                "{req_name} demanded {} from {target_name} and got it!",
                named_card.label()
            ),
            SfxCue::CardSwap,
        )]
    } else {
        vec![GameEvent::public(
            format!(
                "{req_name} demanded {} from {target_name}, but they didn't have one.",
                named_card.label()
            ),
            SfxCue::ButtonTap,
        )]
    }
}

fn apply_favor_give_card(
    state: &mut EkState,
    p_idx: usize,
    target_player: &PlayerId,
    requester: &PlayerId,
    action: EkAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    if &state.players[p_idx].id != target_player {
        return Err(GameActionError::NotYourTurn);
    }
    let EkAction::GiveFavorCard { card } = action else {
        return Err(GameActionError::InvalidPhase(
            "only give_favor_card is allowed during favor_give_card".into(),
        ));
    };
    if !remove_one_card(&mut state.hands[p_idx], card) {
        return Err(GameActionError::RuleViolation(format!(
            "you do not hold a {} card to give",
            card.label()
        )));
    }
    let req_idx = player_index(state, requester)
        .ok_or_else(|| GameActionError::InvalidTarget("unknown requester".into()))?;
    state.hands[req_idx].push(card);
    state.phase = EkPhase::PlayerTurn;

    let target_name = state.players[p_idx].name.clone();
    let req_name = state.players[req_idx].name.clone();
    Ok(vec![
        GameEvent::with_reveal(
            format!("{target_name} handed a card to {req_name}."),
            SfxCue::CardSwap,
            single_card_reveal(
                requester.clone(),
                "Favor Received",
                &format!("{target_name} gave you this card"),
                card,
                target_player.clone(),
            ),
        )
        .with_animation(platform_core::SceneAnimationHint::MoveCard {
            from: platform_core::SceneZone::Hand {
                player_id: target_player.clone(),
                slot: 0,
            },
            to: platform_core::SceneZone::Hand {
                player_id: requester.clone(),
                slot: 0,
            },
            card_key: "back".to_owned(),
            face_up: false,
            count: 1,
        }),
    ])
}

fn apply_combo3_guess(
    state: &mut EkState,
    p_idx: usize,
    requester: &PlayerId,
    target_player: &PlayerId,
    action: EkAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    if &state.players[p_idx].id != requester {
        return Err(GameActionError::NotYourTurn);
    }
    let EkAction::GuessComboCard { card } = action else {
        return Err(GameActionError::InvalidPhase(
            "only guess_combo_card is allowed during combo3_guess".into(),
        ));
    };
    if card == EkCardKind::ExplodingKitten {
        return Err(GameActionError::RuleViolation(
            "cannot ask for Exploding Kitten".into(),
        ));
    }
    let target_idx = player_index(state, target_player)
        .ok_or_else(|| GameActionError::InvalidTarget("unknown target player".into()))?;
    state.phase = EkPhase::PlayerTurn;
    Ok(execute_combo3_steal(state, p_idx, target_idx, card))
}

fn apply_combo5_pick(
    state: &mut EkState,
    p_idx: usize,
    requester: &PlayerId,
    eligible_len: usize,
    action: EkAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    if &state.players[p_idx].id != requester {
        return Err(GameActionError::NotYourTurn);
    }
    let EkAction::PickDiscardCard { discard_index } = action else {
        return Err(GameActionError::InvalidPhase(
            "only pick_discard_card is allowed during combo5_pick".into(),
        ));
    };
    let safe_len = eligible_len.min(state.discard.len());
    if discard_index >= safe_len {
        return Err(GameActionError::InvalidTarget(format!(
            "discard_index {discard_index} out of bounds (eligible: 0..{safe_len})"
        )));
    }
    let picked = state.discard.remove(discard_index);
    state.hands[p_idx].push(picked);
    state.combo5_eligible_len = 0;
    state.phase = EkPhase::PlayerTurn;

    let req_name = &state.players[p_idx].name;
    Ok(vec![GameEvent::public(
        format!(
            "{req_name} reclaimed {} from the discard pile!",
            picked.label()
        ),
        SfxCue::CardSwap,
    )])
}

fn apply_draw_card(state: &mut EkState, p_idx: usize) -> Vec<GameEvent> {
    let Some(card) = (!state.deck.is_empty()).then(|| state.deck.remove(0)) else {
        // Failsafe if deck is unexpectedly empty.
        let survivor = alive_indices(state).into_iter().next().unwrap_or(p_idx);
        return finish_round(state, survivor);
    };

    // Any draw invalidates all players' peeked top-of-deck order.
    for mem in state.bot_future_memory.values_mut() {
        if !mem.is_empty() {
            mem.remove(0);
        }
    }

    let name = state.players[p_idx].name.clone();
    if card != EkCardKind::ExplodingKitten {
        state.hands[p_idx].push(card);
        state.turns_owed = state.turns_owed.saturating_sub(1);
        let mut events = vec![
            GameEvent::public(format!("{name} drew a card safely."), SfxCue::CardDeal)
                .with_animation(platform_core::SceneAnimationHint::MoveCard {
                    from: platform_core::SceneZone::Deck,
                    to: platform_core::SceneZone::Hand {
                        player_id: state.players[p_idx].id.clone(),
                        slot: 0,
                    },
                    card_key: "back".to_owned(),
                    face_up: false,
                    count: 1,
                }),
        ];
        if state.turns_owed == 0 {
            events.extend(advance_to_next_player(state));
        }
        return events;
    }

    // Exploding Kitten drawn! Cannot be Noped. Check for automatic Defuse.
    if remove_one_card(&mut state.hands[p_idx], EkCardKind::Defuse) {
        state.discard.push(EkCardKind::Defuse);
        state.round_defuses[p_idx] = state.round_defuses[p_idx].saturating_add(1);
        state.last_defused_idx = Some(p_idx);
        state.pending_kitten = true;
        state.phase = EkPhase::DefuseInsert {
            player: state.players[p_idx].id.clone(),
        };
        return vec![GameEvent::public(
            format!("{name} drew an Exploding Kitten and DEFUSED it!"),
            SfxCue::Defuse,
        )];
    }

    // No Defuse — player explodes!
    state.alive[p_idx] = false;
    state.elimination_order.push(p_idx);
    state.discard.push(EkCardKind::ExplodingKitten);
    state.bot_future_memory.remove(&state.players[p_idx].id);
    let mut events = vec![GameEvent::public(
        format!("BOOM! {name} drew an Exploding Kitten and exploded!"),
        SfxCue::Explosion,
    )];

    let alive = alive_indices(state);
    if alive.len() <= 1 {
        let survivor = alive.into_iter().next().unwrap_or(p_idx);
        events.extend(finish_round(state, survivor));
    } else {
        events.extend(advance_to_next_player(state));
    }
    events
}

fn apply_defuse_insert(
    state: &mut EkState,
    p_idx: usize,
    player: &PlayerId,
    action: EkAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    if &state.players[p_idx].id != player {
        return Err(GameActionError::NotYourTurn);
    }
    let EkAction::InsertKitten { position } = action else {
        return Err(GameActionError::InvalidPhase(
            "only insert_kitten is allowed during defuse_insert".into(),
        ));
    };
    if position > state.deck.len() {
        return Err(GameActionError::InvalidTarget(format!(
            "position {position} out of range 0..={}",
            state.deck.len()
        )));
    }

    state.deck.insert(position, EkCardKind::ExplodingKitten);
    state.pending_kitten = false;
    state.phase = EkPhase::PlayerTurn;

    // Never leak `position`! Invalidate other players' stale top-of-deck memory.
    state.bot_future_memory.clear();

    let name = state.players[p_idx].name.clone();
    let mut events = vec![
        GameEvent::public(
            format!("{name} secretly slid the Exploding Kitten back into the deck."),
            SfxCue::CardSwap,
        )
        .with_animation(platform_core::SceneAnimationHint::MoveCard {
            from: platform_core::SceneZone::Drawn,
            to: platform_core::SceneZone::Deck,
            card_key: "exploding_kitten".to_owned(),
            face_up: false,
            count: 1,
        }),
    ];

    state.turns_owed = state.turns_owed.saturating_sub(1);
    if state.turns_owed == 0 {
        events.extend(advance_to_next_player(state));
    }
    Ok(events)
}

fn advance_to_next_player(state: &mut EkState) -> Vec<GameEvent> {
    let from = state.active_player_idx;
    if let Some(next_idx) = next_alive_index(state, from) {
        state.active_player_idx = next_idx;
        state.turns_owed = 1;
        state.bot_actions_this_turn = 0;
        state.bot_shuffled_this_turn = false;
        state.last_defused_idx = None;
        Vec::new()
    } else {
        let survivor = alive_indices(state).into_iter().next().unwrap_or(from);
        finish_round(state, survivor)
    }
}

fn finish_round(state: &mut EkState, winner_idx: usize) -> Vec<GameEvent> {
    state.turns_owed = 0;
    state.pending_kitten = false;
    state.pending_action = None;
    state.awaiting_nope_players.clear();
    state.bot_future_memory.clear();
    state.combo5_eligible_len = 0;
    state.rounds_won[winner_idx] = state.rounds_won[winner_idx].saturating_add(1);
    let winner_id = state.players[winner_idx].id.clone();
    let winner_name = state.players[winner_idx].name.clone();
    state.round_winner_id = Some(winner_id.clone());

    let total_players = state.players.len();
    let mut player_results: Vec<EkRoundResult> = state
        .players
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            let survived = idx == winner_idx || state.alive[idx];
            let placement = if idx == winner_idx {
                1
            } else if let Some(elim_pos) = state.elimination_order.iter().position(|&e| e == idx) {
                total_players - elim_pos
            } else {
                2
            };
            EkRoundResult {
                player_id: p.id.clone(),
                name: p.name.clone(),
                survived,
                placement,
                cards_left: state.hands[idx].len(),
                round_defuses: state.round_defuses[idx],
                rounds_won: state.rounds_won[idx],
                is_round_winner: idx == winner_idx,
            }
        })
        .collect();
    player_results.sort_by_key(|r| r.placement);

    state.last_round_summary = Some(EkRoundSummary {
        round_number: state.round_number,
        winner_id: winner_id.clone(),
        winner_name: winner_name.clone(),
        player_results,
    });

    if state.rounds_won[winner_idx] >= state.rules.rounds_to_win {
        state.phase = EkPhase::GameOver;
        state.winner_ids = vec![winner_id];
        vec![GameEvent::public(
            format!("Match over! {winner_name} survived and wins Exploding Kittens!"),
            SfxCue::Victory,
        )]
    } else {
        state.phase = EkPhase::RoundEnd;
        vec![GameEvent::public(
            format!(
                "Round {} over! {winner_name} survived ({}/{} wins).",
                state.round_number, state.rounds_won[winner_idx], state.rules.rounds_to_win
            ),
            SfxCue::RoundEnd,
        )]
    }
}

fn format_nope_prompt(state: &EkState, pending: &PendingAction) -> String {
    let req_name = &state.players[pending.requester_idx].name;
    let label = pending.kind.short_label();
    let target_clause = pending
        .kind
        .target_player()
        .and_then(|id| player_index(state, id))
        .map(|idx| format!(" on {}", state.players[idx].name))
        .unwrap_or_default();
    let detail_clause = match &pending.kind {
        PendingActionKind::Combo3 {
            named_card: Some(card),
            ..
        } => format!(" (asking for {})", card.label()),
        PendingActionKind::Combo5 {
            eligible_len,
            discard_index: Some(idx),
        } if *idx < (*eligible_len).min(state.discard.len()) => {
            format!(" (for {})", state.discard[*idx].label())
        }
        _ => String::new(),
    };

    if pending.nope_count == 0 {
        format!("{req_name} plays {label}{target_clause}{detail_clause} — Nope?")
    } else if pending.nope_count % 2 == 1 {
        let last_name = &state.players[pending.last_actor_idx].name;
        format!(
            "NOPE! (x{}) {last_name} cancelled {req_name}'s {label}{target_clause} — Yup?",
            pending.nope_count
        )
    } else {
        let last_name = &state.players[pending.last_actor_idx].name;
        format!(
            "YUP! (x{}) {last_name} revived {req_name}'s {label}{target_clause} — Nope?",
            pending.nope_count
        )
    }
}

fn build_nope_projection(state: &EkState) -> (Option<PendingActionView>, Option<String>, u8) {
    let Some(pending) = &state.pending_action else {
        return (None, None, 0);
    };
    let requested_discard_card = match &pending.kind {
        PendingActionKind::Combo5 {
            eligible_len,
            discard_index: Some(idx),
        } if *idx < (*eligible_len).min(state.discard.len()) => Some(state.discard[*idx]),
        _ => None,
    };
    let view = PendingActionView {
        requester_id: pending.requester_id.clone(),
        requester_name: state.players[pending.requester_idx].name.clone(),
        kind: pending.kind.clone(),
        label: pending.kind.short_label().to_owned(),
        played_cards: pending.played_cards.clone(),
        last_actor_id: pending.last_actor_id.clone(),
        last_actor_name: state.players[pending.last_actor_idx].name.clone(),
        nope_count: pending.nope_count,
        currently_cancelled: pending.nope_count % 2 == 1,
        requested_discard_card,
    };
    let prompt = format_nope_prompt(state, pending);
    (Some(view), Some(prompt), pending.nope_count)
}

fn current_combo5_eligible_len(state: &EkState) -> usize {
    match &state.phase {
        EkPhase::Combo5Pick { eligible_len, .. } => (*eligible_len).min(state.discard.len()),
        EkPhase::NopeWindow => state.combo5_eligible_len.min(state.discard.len()),
        _ => state.discard.len(),
    }
}

fn build_seat_views(state: &EkState) -> Vec<EkSeatView> {
    let total = state.players.len();
    state
        .players
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            let elimination_rank = if state.round_winner_id.as_ref() == Some(&p.id) {
                Some(1)
            } else {
                state
                    .elimination_order
                    .iter()
                    .position(|&e| e == idx)
                    .map(|pos| total - pos)
            };

            EkSeatView {
                id: p.id.clone(),
                name: p.name.clone(),
                avatar: p.avatar,
                is_bot: p.is_bot,
                alive: state.alive[idx],
                hand_count: state.hands[idx].len(),
                rounds_won: state.rounds_won[idx],
                round_defuses: state.round_defuses[idx],
                defused_recently: state.last_defused_idx == Some(idx)
                    || matches!(&state.phase, EkPhase::DefuseInsert { player } if player == &p.id),
                awaiting_nope: state.awaiting_nope_players.contains(&p.id),
                elimination_rank,
            }
        })
        .collect()
}

fn build_scene_chrome(state: &EkState) -> (String, Option<String>, Option<String>, Vec<SceneCard>) {
    match &state.phase {
        EkPhase::PlayerTurn => {
            let active_name = &state.players[state.active_player_idx].name;
            if state.turns_owed >= 2 {
                (
                    format!("ATTACK x{}", state.turns_owed),
                    Some(format!("{active_name} owes {} turns!", state.turns_owed)),
                    Some("#ff7f11".to_owned()),
                    Vec::new(),
                )
            } else {
                ("PLAYER TURN".to_owned(), None, None, Vec::new())
            }
        }
        EkPhase::NopeWindow => {
            let mut center_cards = Vec::new();
            let (banner, accent) = if let Some(pending) = &state.pending_action {
                for &card in &pending.played_cards {
                    center_cards.push(ek_scene_card(card, Some(pending.requester_id.clone())));
                }
                for _ in 0..usize::from(pending.nope_count.min(4)) {
                    center_cards.push(ek_scene_card(
                        EkCardKind::Nope,
                        Some(pending.last_actor_id.clone()),
                    ));
                }
                let text = format_nope_prompt(state, pending);
                let hex = if pending.nope_count % 2 == 1 {
                    "#ff4d9e"
                } else {
                    "#22b8cf"
                };
                (Some(text), Some(hex.to_owned()))
            } else {
                (None, None)
            };
            ("NOPE WINDOW".to_owned(), banner, accent, center_cards)
        }
        EkPhase::FavorGiveCard {
            target_player,
            requester,
        } => {
            let target_name = player_index(state, target_player)
                .map(|i| state.players[i].name.as_str())
                .unwrap_or("Target");
            let req_name = player_index(state, requester)
                .map(|i| state.players[i].name.as_str())
                .unwrap_or("Player");
            (
                "FAVOR".to_owned(),
                Some(format!("{target_name} owes {req_name} a Favor card!")),
                Some("#fcc419".to_owned()),
                vec![ek_scene_card(EkCardKind::Favor, Some(requester.clone()))],
            )
        }
        EkPhase::DefuseInsert { player } => {
            let name = player_index(state, player)
                .map(|i| state.players[i].name.as_str())
                .unwrap_or("Player");
            (
                "DEFUSED!".to_owned(),
                Some(format!(
                    "{name} DEFUSED an Exploding Kitten — hiding it in the deck..."
                )),
                Some("#2ecc71".to_owned()),
                vec![
                    ek_scene_card(EkCardKind::ExplodingKitten, Some(player.clone())),
                    ek_scene_card(EkCardKind::Defuse, Some(player.clone())),
                ],
            )
        }
        EkPhase::Combo3Guess {
            requester,
            target_player,
        } => {
            let req_name = player_index(state, requester)
                .map(|i| state.players[i].name.as_str())
                .unwrap_or("Player");
            let target_name = player_index(state, target_player)
                .map(|i| state.players[i].name.as_str())
                .unwrap_or("Target");
            (
                "3-CARD COMBO".to_owned(),
                Some(format!(
                    "{req_name} is demanding a card from {target_name}!"
                )),
                Some("#845ef7".to_owned()),
                Vec::new(),
            )
        }
        EkPhase::Combo5Pick { requester, .. } => {
            let req_name = player_index(state, requester)
                .map(|i| state.players[i].name.as_str())
                .unwrap_or("Player");
            (
                "5-CARD COMBO".to_owned(),
                Some(format!(
                    "{req_name} is reclaiming a card from the discard pile!"
                )),
                Some("#3b82f6".to_owned()),
                Vec::new(),
            )
        }
        EkPhase::RoundEnd => {
            let text = state
                .last_round_summary
                .as_ref()
                .map(|s| format!("{} survived Round {}!", s.winner_name, s.round_number));
            (
                "ROUND END".to_owned(),
                text,
                Some("#ffd43b".to_owned()),
                Vec::new(),
            )
        }
        EkPhase::GameOver => {
            let text = state
                .last_round_summary
                .as_ref()
                .map(|s| format!("{} wins Exploding Kittens!", s.winner_name));
            (
                "GAME OVER".to_owned(),
                text,
                Some("#ffd43b".to_owned()),
                Vec::new(),
            )
        }
    }
}

fn build_standings(state: &EkState) -> Vec<SceneStanding> {
    let total = state.players.len();
    let mut entries: Vec<(usize, SceneStanding)> = state
        .players
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            let is_winner = state.winner_ids.contains(&p.id)
                || (matches!(state.phase, EkPhase::RoundEnd)
                    && state.round_winner_id.as_ref() == Some(&p.id));
            let alive = state.alive[idx];
            let elim_pos = state.elimination_order.iter().position(|&e| e == idx);
            let placement_key = if is_winner {
                0
            } else if alive {
                1
            } else {
                2 + (total.saturating_sub(elim_pos.unwrap_or(0)))
            };
            let badge = if is_winner {
                "SURVIVOR".to_owned()
            } else if !alive {
                "ELIMINATED".to_owned()
            } else if state.last_defused_idx == Some(idx) {
                "DEFUSED".to_owned()
            } else {
                "ALIVE".to_owned()
            };
            let d = state.round_defuses[idx];
            let delta_label = format!("{d} defuse{}", if d == 1 { "" } else { "s" });

            (
                placement_key,
                SceneStanding {
                    player_id: p.id.clone(),
                    name: p.name.clone(),
                    avatar: p.avatar,
                    score: i32::from(state.rounds_won[idx]),
                    delta_label,
                    badge,
                    is_winner,
                },
            )
        })
        .collect();

    entries.sort_by_key(|(pk, s)| (std::cmp::Reverse(s.score), *pk));
    entries.into_iter().map(|(_, s)| s).collect()
}

fn ek_scene_card(card: EkCardKind, owner_id: Option<PlayerId>) -> SceneCard {
    SceneCard::face_up(
        card.as_key(),
        card.label(),
        Some(card.sublabel().to_owned()),
        card.accent_hex(),
        owner_id,
    )
}

fn single_card_reveal(
    recipient: PlayerId,
    title: &str,
    subtitle: &str,
    card: EkCardKind,
    owner_id: PlayerId,
) -> PrivateRevealEvent {
    PrivateRevealEvent {
        recipient,
        title: title.to_owned(),
        subtitle: subtitle.to_owned(),
        cards: vec![RevealedCard {
            card_key: card.as_key().to_owned(),
            label: card.label().to_owned(),
            sublabel: Some(card.sublabel().to_owned()),
            accent_hex: card.accent_hex().to_owned(),
            numeric_value: None,
            owner_id: Some(owner_id),
            slot_index: None,
        }],
        reason: RevealReason::SecretInspect,
    }
}
