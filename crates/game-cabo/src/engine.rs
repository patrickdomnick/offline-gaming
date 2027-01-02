use crate::bot::{BotMemory, bot_decide};
use crate::rules::{CaboEndMode, CaboRules, GAME_ID, built_in_presets, rule_schema};
use crate::types::{
    CaboAction, CaboPhase, CaboPlayerView, CaboTvView, CardAbility, PlayerRoundResult,
    PlayerTableView, RoundSummary, TurnStage, VisibleCardSlot, card_ability,
};
use platform_core::{
    CardKeySpec, GameActionError, GameDescriptor, GameEvent, GameModule, PlayerId, PlayerInfo,
    PrivateRevealEvent, RevealReason, RevealedCard, RuleValue, SceneCard, SceneSeat, SceneStanding,
    SeatCardLayout, SfxCue, TableSceneSpec,
};
use rand::SeedableRng;
use rand::seq::SliceRandom;
use rand_chacha::ChaCha8Rng;
use std::collections::{BTreeMap, BTreeSet};

/// Minimum and maximum seats supported by CABO (Second Edition).
pub const MIN_PLAYERS: usize = 2;
pub const MAX_PLAYERS: usize = 4;

/// Single card inside a player's row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardState {
    pub value: u8,
    pub face_up: bool,
}

/// Complete authoritative state for a CABO match.
#[derive(Debug, Clone)]
pub struct CaboState {
    pub rules: CaboRules,
    pub players: Vec<PlayerInfo>,
    pub phase: CaboPhase,
    pub round_number: u16,
    pub deck: Vec<u8>,
    pub discard: Vec<u8>,
    pub hands: Vec<Vec<CardState>>,
    pub total_scores: Vec<u16>,
    pub last_round_scores: Vec<u16>,
    pub resets_used: Vec<u8>,
    pub start_player_idx: usize,
    pub active_player_idx: usize,
    pub turn_stage: TurnStage,
    pub turns_completed: u32,
    pub drawn_card: Option<u8>,
    pub drawn_from_discard: bool,
    pub cabo_caller_idx: Option<usize>,
    pub final_turns_left: usize,
    pub initial_peeked_slots: Vec<Vec<usize>>,
    pub initial_ready: Vec<bool>,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
    pub bot_memories: BTreeMap<PlayerId, BotMemory>,
}

/// Builds the official 52-card CABO (Second Edition) deck:
/// two `0`s, four each of `1..=12`, and two `13`s.
pub fn build_standard_deck() -> Vec<u8> {
    let mut deck = Vec::with_capacity(52);
    deck.extend([0, 0]);
    for value in 1..=12u8 {
        deck.extend([value; 4]);
    }
    deck.extend([13, 13]);
    debug_assert_eq!(deck.len(), 52);
    deck
}

/// Unit plugin implementing [`GameModule`] for CABO (Second Edition).
#[derive(Debug, Default, Clone, Copy)]
pub struct CaboGame;

impl GameModule for CaboGame {
    type State = CaboState;
    type Action = CaboAction;
    type PlayerView = CaboPlayerView;
    type TvView = CaboTvView;

    fn descriptor(&self) -> GameDescriptor {
        let mut card_keys = vec![CardKeySpec::new("back", "Card Back", "Back")];
        for v in 0..=13u8 {
            let (label, category) = match v {
                0 => ("0 (Crown)".to_owned(), "Low"),
                7 | 8 => (format!("{v} (PEEK)"), "Ability"),
                9 | 10 => (format!("{v} (SPY)"), "Ability"),
                11 | 12 => (format!("{v} (SWAP)"), "Ability"),
                13 => ("13 (Risk)".to_owned(), "High"),
                _ => (v.to_string(), "Number"),
            };
            card_keys.push(CardKeySpec::new(format!("rank_{v}"), label, category));
        }

        GameDescriptor {
            id: GAME_ID.into(),
            name: "CABO (2nd Edition)".into(),
            tagline: "Bluff, peek, spy, and swap your way to the lowest hand.".into(),
            min_players: MIN_PLAYERS,
            max_players: MAX_PLAYERS,
            rule_schema: rule_schema(),
            default_rules: CaboRules::default().to_map(),
            built_in_presets: built_in_presets(),
            card_keys,
        }
    }

    fn validate_rules(&self, rules: &BTreeMap<String, RuleValue>) -> Result<(), String> {
        CaboRules::from_map(rules).map(|_| ())
    }

    fn new_match(
        &self,
        players: &[PlayerInfo],
        rules: &BTreeMap<String, RuleValue>,
        seed: u64,
    ) -> Result<Self::State, String> {
        if players.len() < MIN_PLAYERS || players.len() > MAX_PLAYERS {
            return Err(format!(
                "CABO requires {MIN_PLAYERS}..={MAX_PLAYERS} players, got {}",
                players.len()
            ));
        }
        let parsed_rules = CaboRules::from_map(rules)?;
        let count = players.len();
        let (deck, discard, hands) = deal_round(count, seed);
        let bot_memories = players
            .iter()
            .map(|p| (p.id.clone(), BotMemory::default()))
            .collect();

        Ok(CaboState {
            rules: parsed_rules,
            players: players.to_vec(),
            phase: CaboPhase::InitialPeek,
            round_number: 1,
            deck,
            discard,
            hands,
            total_scores: vec![0; count],
            last_round_scores: vec![0; count],
            resets_used: vec![0; count],
            start_player_idx: 0,
            active_player_idx: 0,
            turn_stage: TurnStage::ChooseAction,
            turns_completed: 0,
            drawn_card: None,
            drawn_from_discard: false,
            cabo_caller_idx: None,
            final_turns_left: 0,
            initial_peeked_slots: vec![Vec::new(); count],
            initial_ready: vec![false; count],
            last_round_summary: None,
            winner_ids: Vec::new(),
            bot_memories,
        })
    }

    fn apply_action(
        &self,
        state: &mut Self::State,
        player_id: &PlayerId,
        action: Self::Action,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        match state.phase {
            CaboPhase::InitialPeek => apply_initial_peek_action(state, player_id, action),
            CaboPhase::Playing => apply_playing_action(state, player_id, action),
            CaboPhase::RoundEnd => Err(GameActionError::InvalidPhase(
                "round has ended; start the next round".into(),
            )),
            CaboPhase::GameOver => Err(GameActionError::InvalidPhase(
                "match is already over".into(),
            )),
        }
    }

    fn start_next_round(
        &self,
        state: &mut Self::State,
        seed: u64,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        if state.phase != CaboPhase::RoundEnd {
            return Err(GameActionError::InvalidPhase(
                "can only start next round from round_end phase".into(),
            ));
        }

        let count = state.players.len();
        let next_starter = select_next_starter(&state.last_round_scores, state.start_player_idx);
        let (deck, discard, hands) = deal_round(count, seed);

        state.round_number = state.round_number.saturating_add(1);
        state.deck = deck;
        state.discard = discard;
        state.hands = hands;
        state.start_player_idx = next_starter;
        state.active_player_idx = next_starter;
        state.turn_stage = TurnStage::ChooseAction;
        state.turns_completed = 0;
        state.drawn_card = None;
        state.drawn_from_discard = false;
        state.cabo_caller_idx = None;
        state.final_turns_left = 0;
        state.initial_peeked_slots = vec![Vec::new(); count];
        state.initial_ready = vec![false; count];
        state.phase = CaboPhase::InitialPeek;
        for mem in state.bot_memories.values_mut() {
            mem.clear();
        }

        let starter_name = &state.players[next_starter].name;
        Ok(vec![
            GameEvent::public(
                format!(
                    "Round {} begins! {starter_name} goes first after initial peeks.",
                    state.round_number
                ),
                SfxCue::CardDeal,
            )
            .with_animation(platform_core::SceneAnimationHint::DealBurst {
                count: (count * 4).min(24) as u8,
            }),
        ])
    }

    fn project_for_player(
        &self,
        state: &Self::State,
        viewer: Option<&PlayerId>,
    ) -> Self::PlayerView {
        let active_player_id = state.players[state.active_player_idx].id.clone();
        let is_active_viewer = viewer.is_some_and(|v| v == &active_player_id);
        let drawn_card = if is_active_viewer
            && matches!(
                state.turn_stage,
                TurnStage::DecideDrawnCard | TurnStage::PlaceDiscardCard
            ) {
            state.drawn_card
        } else {
            None
        };

        let (viewer_peeks_remaining, viewer_ready) = viewer
            .and_then(|v| state.players.iter().position(|p| &p.id == v))
            .map(|idx| {
                let required = state.hands[idx].len().min(2) as u8;
                let done = state.initial_peeked_slots[idx].len() as u8;
                let ready = state.initial_ready[idx];
                let remaining = if state.phase == CaboPhase::InitialPeek && !ready {
                    required.saturating_sub(done)
                } else {
                    0
                };
                (remaining, ready)
            })
            .unwrap_or((0, false));

        CaboPlayerView {
            phase: state.phase,
            round_number: state.round_number,
            rules: state.rules.clone(),
            deck_count: state.deck.len(),
            discard_top: state.discard.last().copied(),
            discard_count: state.discard.len(),
            active_player_id,
            turn_stage: state.turn_stage,
            cabo_caller_id: state.cabo_caller_idx.map(|i| state.players[i].id.clone()),
            turns_remaining_after_cabo: state.cabo_caller_idx.map(|_| state.final_turns_left),
            drawn_card,
            pending_ability: pending_ability(state.turn_stage),
            players: build_player_table_views(state),
            viewer_id: viewer.cloned(),
            viewer_peeks_remaining,
            viewer_ready,
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_for_tv(&self, state: &Self::State) -> Self::TvView {
        let drawn_discard_card = if state.drawn_from_discard {
            state.drawn_card
        } else {
            None
        };
        CaboTvView {
            phase: state.phase,
            round_number: state.round_number,
            rules: state.rules.clone(),
            deck_count: state.deck.len(),
            discard_top: state.discard.last().copied(),
            discard_count: state.discard.len(),
            active_player_id: state.players[state.active_player_idx].id.clone(),
            turn_stage: state.turn_stage,
            cabo_caller_id: state.cabo_caller_idx.map(|i| state.players[i].id.clone()),
            turns_remaining_after_cabo: state.cabo_caller_idx.map(|_| state.final_turns_left),
            active_has_drawn_card: state.drawn_card.is_some(),
            drawn_from_discard: state.drawn_from_discard,
            drawn_discard_card,
            pending_ability: pending_ability(state.turn_stage),
            players: build_player_table_views(state),
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_table_scene(&self, state: &Self::State) -> TableSceneSpec {
        let phase_label = match state.phase {
            CaboPhase::InitialPeek => "PEEK 2 CARDS".to_owned(),
            CaboPhase::Playing => match state.turn_stage {
                TurnStage::ChooseAction => "CHOOSE ACTION".to_owned(),
                TurnStage::DecideDrawnCard => "DECIDE DRAWN CARD".to_owned(),
                TurnStage::PlaceDiscardCard => "PLACE DISCARD".to_owned(),
                TurnStage::AbilityPeekOwn => "PEEK ABILITY".to_owned(),
                TurnStage::AbilitySpyOther => "SPY ABILITY".to_owned(),
                TurnStage::AbilitySwap => "SWAP ABILITY".to_owned(),
            },
            CaboPhase::RoundEnd => "ROUND END".to_owned(),
            CaboPhase::GameOver => "GAME OVER".to_owned(),
        };

        let (banner_text, banner_accent_hex) = if state.phase == CaboPhase::Playing
            && let Some(cidx) = state.cabo_caller_idx
        {
            let caller = &state.players[cidx].name;
            (
                Some(format!(
                    "{caller} CALLED CABO! ({} turn(s) left)",
                    state.final_turns_left
                )),
                Some("#ff4d9e".to_owned()),
            )
        } else {
            (None, None)
        };

        let discard_top = state
            .discard
            .last()
            .copied()
            .map(|v| cabo_scene_card(v, true, None));

        let seats: Vec<platform_core::SceneSeat> = state
            .players
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let is_active = state.phase == CaboPhase::Playing && idx == state.active_player_idx;
                let called_cabo = state.cabo_caller_idx == Some(idx);
                let show_all = matches!(state.phase, CaboPhase::RoundEnd | CaboPhase::GameOver);
                let cards = state.hands[idx]
                    .iter()
                    .map(|c| {
                        if c.face_up || show_all {
                            cabo_scene_card(c.value, true, Some(p.id.clone()))
                        } else {
                            SceneCard::face_down(Some(p.id.clone()))
                        }
                    })
                    .collect();
                let status_badge = if called_cabo {
                    Some("CABO!".to_owned())
                } else if state.phase == CaboPhase::InitialPeek && state.initial_ready[idx] {
                    Some("READY".to_owned())
                } else {
                    None
                };

                SceneSeat {
                    player_id: p.id.clone(),
                    name: p.name.clone(),
                    avatar: p.avatar,
                    is_bot: p.is_bot,
                    connected: p.connected,
                    is_active,
                    is_highlighted: called_cabo,
                    status_badge,
                    score_label: format!("{} pts", state.total_scores[idx]),
                    layout: SeatCardLayout::Row,
                    cards,
                }
            })
            .collect();

        let standings = if let Some(summary) = &state.last_round_summary {
            let mut entries: Vec<SceneStanding> = summary
                .player_results
                .iter()
                .map(|r| {
                    let is_kamikaze = summary.kamikaze_player.as_ref() == Some(&r.player_id);
                    let is_caller = summary.cabo_caller.as_ref() == Some(&r.player_id);
                    let badge = if is_kamikaze {
                        "KAMIKAZE!".to_owned()
                    } else if r.reset_triggered {
                        "RESET!".to_owned()
                    } else if is_caller && summary.cabo_success == Some(false) {
                        "FAILED CABO".to_owned()
                    } else if is_caller {
                        "CALLED CABO".to_owned()
                    } else {
                        String::new()
                    };
                    let delta_label = if r.round_delta > r.raw_sum {
                        format!("+{} (+{} pen)", r.raw_sum, r.round_delta - r.raw_sum)
                    } else {
                        format!("+{}", r.round_delta)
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
                        score: i32::from(r.new_total),
                        delta_label,
                        badge,
                        is_winner: state.winner_ids.contains(&r.player_id) || r.is_winner,
                    }
                })
                .collect();
            entries.sort_by_key(|s| s.score);
            entries
        } else {
            let mut entries: Vec<SceneStanding> = state
                .players
                .iter()
                .enumerate()
                .map(|(idx, p)| SceneStanding {
                    player_id: p.id.clone(),
                    name: p.name.clone(),
                    avatar: p.avatar,
                    score: i32::from(state.total_scores[idx]),
                    delta_label: String::new(),
                    badge: String::new(),
                    is_winner: state.winner_ids.contains(&p.id),
                })
                .collect();
            entries.sort_by_key(|s| s.score);
            entries
        };

        let rule_summary = match state.rules.end_mode {
            CaboEndMode::ScoreLimit => format!(
                "Score Limit: {} pts | Fail Pen: +{} | Reset: {} | Kamikaze: {}",
                state.rules.target_score,
                state.rules.cabo_fail_penalty,
                if state.rules.exact_reset_enabled {
                    format!("->{}", state.rules.exact_reset_target)
                } else {
                    "Off".to_owned()
                },
                if state.rules.kamikaze_enabled {
                    "On"
                } else {
                    "Off"
                }
            ),
            CaboEndMode::FixedRounds => format!(
                "Fixed Rounds: {} | Fail Pen: +{} | Kamikaze: {}",
                state.rules.fixed_rounds,
                state.rules.cabo_fail_penalty,
                if state.rules.kamikaze_enabled {
                    "On"
                } else {
                    "Off"
                }
            ),
        };

        let show_podium = matches!(state.phase, CaboPhase::RoundEnd | CaboPhase::GameOver);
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
        let center_cards = state
            .drawn_card
            .map(|v| {
                let card = if state.drawn_from_discard {
                    cabo_scene_card(
                        v,
                        true,
                        Some(state.players[state.active_player_idx].id.clone()),
                    )
                } else {
                    SceneCard::face_down(Some(state.players[state.active_player_idx].id.clone()))
                };
                vec![card.with_selected(true).with_highlighted(true)]
            })
            .unwrap_or_default();
        let is_ability_duel = state.phase == CaboPhase::Playing
            && matches!(
                state.turn_stage,
                TurnStage::AbilitySpyOther | TurnStage::AbilitySwap
            );
        let stage_mode = if show_podium {
            platform_core::StageMode::RoundPodium
        } else if is_ability_duel {
            platform_core::StageMode::DuelFocus
        } else {
            platform_core::StageMode::TableRing
        };
        let tension_level = if state.cabo_caller_idx.is_some() {
            if state.final_turns_left <= 1 { 95 } else { 82 }
        } else if is_ability_duel {
            58
        } else {
            24
        };
        TableSceneSpec {
            game_id: GAME_ID.to_owned(),
            game_title: "CABO".to_owned(),
            phase_label,
            banner_text,
            banner_accent_hex,
            round_label: format!("Round {}", state.round_number),
            deck_count: state.deck.len(),
            deck_back_key: "back".to_owned(),
            discard_top,
            discard_count: state.discard.len(),
            center_cards,
            seats,
            standings,
            show_podium,
            can_next_round: state.phase == CaboPhase::RoundEnd,
            match_over: state.phase == CaboPhase::GameOver,
            rule_summary,
            current_player_id: current_player_id.clone(),
            next_player_id,
            turn_direction: platform_core::TurnDirection::Clockwise,
            stage_mode,
            tension_level,
            focus_player_id: current_player_id,
            prompt_title: state.cabo_caller_idx.map(|_| "CABO CALLED".to_owned()),
            prompt_detail: state
                .cabo_caller_idx
                .map(|_| format!("{} final turn(s) remaining", state.final_turns_left)),
            show_direction_ring: false,
            ..TableSceneSpec::default()
        }
    }

    fn is_match_over(&self, state: &Self::State) -> bool {
        state.phase == CaboPhase::GameOver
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

fn deal_round(player_count: usize, seed: u64) -> (Vec<u8>, Vec<u8>, Vec<Vec<CardState>>) {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut deck = build_standard_deck();
    deck.shuffle(&mut rng);

    let mut hands = vec![Vec::with_capacity(4); player_count];
    for _ in 0..4 {
        for hand in &mut hands {
            let value = deck.pop().expect("52-card deck holds 4 cards per player");
            hand.push(CardState {
                value,
                face_up: false,
            });
        }
    }

    let first_discard = deck.pop().expect("52-card deck leaves a top discard card");
    (deck, vec![first_discard], hands)
}

fn select_next_starter(last_round_scores: &[u16], prev_starter: usize) -> usize {
    let count = last_round_scores.len();
    let min_score = last_round_scores.iter().copied().min().unwrap_or(0);
    for offset in 0..count {
        let idx = (prev_starter + offset) % count;
        if last_round_scores[idx] == min_score {
            return idx;
        }
    }
    prev_starter % count
}

fn pending_ability(turn_stage: TurnStage) -> Option<CardAbility> {
    match turn_stage {
        TurnStage::AbilityPeekOwn => Some(CardAbility::PeekOwn),
        TurnStage::AbilitySpyOther => Some(CardAbility::SpyOther),
        TurnStage::AbilitySwap => Some(CardAbility::Swap),
        _ => None,
    }
}

fn build_player_table_views(state: &CaboState) -> Vec<PlayerTableView> {
    state
        .players
        .iter()
        .enumerate()
        .map(|(idx, player)| PlayerTableView {
            id: player.id.clone(),
            name: player.name.clone(),
            avatar: player.avatar,
            is_bot: player.is_bot,
            cards: state.hands[idx]
                .iter()
                .map(|c| VisibleCardSlot {
                    face_up: c.face_up,
                    // Never project the value of a face-down card to any client or TV.
                    value: if c.face_up { Some(c.value) } else { None },
                })
                .collect(),
            total_score: state.total_scores[idx],
            last_round_score: state.last_round_scores[idx],
            resets_used: state.resets_used[idx],
            called_cabo: state.cabo_caller_idx == Some(idx),
            initial_peeks_done: state.initial_peeked_slots[idx].len() as u8,
            initial_ready: state.initial_ready[idx],
        })
        .collect()
}

fn player_index(state: &CaboState, player_id: &PlayerId) -> Option<usize> {
    state.players.iter().position(|p| &p.id == player_id)
}

fn apply_initial_peek_action(
    state: &mut CaboState,
    player_id: &PlayerId,
    action: CaboAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    let idx = player_index(state, player_id)
        .ok_or_else(|| GameActionError::InvalidTarget("unknown player seat".into()))?;

    match action {
        CaboAction::InitialPeek { slot_index } => {
            if state.initial_ready[idx] {
                return Err(GameActionError::RuleViolation(
                    "already confirmed ready".into(),
                ));
            }
            let max_peeks = state.hands[idx].len().min(2);
            if state.initial_peeked_slots[idx].len() >= max_peeks {
                return Err(GameActionError::RuleViolation(
                    "already used all initial peeks".into(),
                ));
            }
            if slot_index >= state.hands[idx].len() {
                return Err(GameActionError::InvalidTarget(format!(
                    "slot index {slot_index} out of bounds"
                )));
            }
            if state.initial_peeked_slots[idx].contains(&slot_index) {
                return Err(GameActionError::InvalidTarget(
                    "already peeked that card".into(),
                ));
            }

            state.initial_peeked_slots[idx].push(slot_index);
            let value = state.hands[idx][slot_index].value;
            if let Some(mem) = state.bot_memories.get_mut(player_id) {
                mem.remember_own(slot_index, value);
            }

            let name = state.players[idx].name.clone();
            Ok(vec![
                GameEvent::with_reveal(
                    format!("{name} peeked at card #{}.", slot_index + 1),
                    SfxCue::CardFlip,
                    cabo_private_reveal(
                        player_id.clone(),
                        player_id.clone(),
                        slot_index,
                        value,
                        RevealReason::InitialPeek,
                    ),
                )
                .with_animation(platform_core::SceneAnimationHint::SelectCard {
                    zone: platform_core::SceneZone::Hand {
                        player_id: player_id.clone(),
                        slot: slot_index,
                    },
                    label: "PEEK".to_owned(),
                }),
            ])
        }
        CaboAction::ConfirmReady => {
            if state.initial_ready[idx] {
                return Err(GameActionError::RuleViolation(
                    "already confirmed ready".into(),
                ));
            }
            let required = state.hands[idx].len().min(2);
            if state.initial_peeked_slots[idx].len() < required {
                return Err(GameActionError::RuleViolation(format!(
                    "peek at {required} cards before confirming ready"
                )));
            }
            state.initial_ready[idx] = true;
            let name = state.players[idx].name.clone();
            let mut events = vec![GameEvent::public(
                format!("{name} is ready."),
                SfxCue::ButtonTap,
            )];

            if state.initial_ready.iter().all(|&r| r) {
                state.phase = CaboPhase::Playing;
                state.turn_stage = TurnStage::ChooseAction;
                state.active_player_idx = state.start_player_idx;
                let starter_name = state.players[state.active_player_idx].name.clone();
                events.push(GameEvent::public(
                    format!("All players ready! {starter_name}'s turn."),
                    SfxCue::CardDeal,
                ));
            }
            Ok(events)
        }
        _ => Err(GameActionError::InvalidPhase(
            "only initial_peek and confirm_ready are allowed during initial_peek".into(),
        )),
    }
}

fn apply_playing_action(
    state: &mut CaboState,
    player_id: &PlayerId,
    action: CaboAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    let active_idx = state.active_player_idx;
    if &state.players[active_idx].id != player_id {
        return Err(GameActionError::NotYourTurn);
    }

    match (state.turn_stage, action) {
        (TurnStage::ChooseAction, CaboAction::DrawDeck) => {
            let Some(card) = state.deck.pop() else {
                return Ok(end_round(state, true));
            };
            state.drawn_card = Some(card);
            state.drawn_from_discard = false;
            state.turn_stage = TurnStage::DecideDrawnCard;
            let name = &state.players[active_idx].name;
            Ok(vec![
                GameEvent::public(
                    format!("{name} drew a card from the deck."),
                    SfxCue::CardFlip,
                )
                .with_animation(platform_core::SceneAnimationHint::MoveCard {
                    from: platform_core::SceneZone::Deck,
                    to: platform_core::SceneZone::Drawn,
                    card_key: "back".to_owned(),
                    face_up: false,
                    count: 1,
                }),
            ])
        }
        (TurnStage::ChooseAction, CaboAction::DrawDiscard) => {
            let Some(card) = state.discard.pop() else {
                return Err(GameActionError::RuleViolation(
                    "discard pile is empty".into(),
                ));
            };
            state.drawn_card = Some(card);
            state.drawn_from_discard = true;
            state.turn_stage = TurnStage::PlaceDiscardCard;
            let name = &state.players[active_idx].name;
            Ok(vec![
                GameEvent::public(
                    format!("{name} took {card} from the discard pile."),
                    SfxCue::CardFlip,
                )
                .with_animation(platform_core::SceneAnimationHint::MoveCard {
                    from: platform_core::SceneZone::Discard,
                    to: platform_core::SceneZone::Drawn,
                    card_key: format!("rank_{card}"),
                    face_up: true,
                    count: 1,
                }),
            ])
        }
        (TurnStage::ChooseAction, CaboAction::CallCabo) => {
            if state.cabo_caller_idx.is_some() {
                return Err(GameActionError::RuleViolation(
                    "CABO has already been called this round".into(),
                ));
            }
            state.cabo_caller_idx = Some(active_idx);
            state.final_turns_left = state.players.len().saturating_sub(1);
            let name = state.players[active_idx].name.clone();
            let mut events = vec![GameEvent::public(
                format!("{name} called CABO!"),
                SfxCue::CaboCalled,
            )];
            events.extend(advance_after_cabo_call(state));
            Ok(events)
        }
        (TurnStage::DecideDrawnCard, CaboAction::DiscardDrawn) => {
            let card = state
                .drawn_card
                .take()
                .ok_or_else(|| GameActionError::InvalidPhase("no drawn card to discard".into()))?;
            state.drawn_from_discard = false;
            state.discard.push(card);
            let name = state.players[active_idx].name.clone();

            let discard_anim = platform_core::SceneAnimationHint::MoveCard {
                from: platform_core::SceneZone::Drawn,
                to: platform_core::SceneZone::Discard,
                card_key: format!("rank_{card}"),
                face_up: true,
                count: 1,
            };
            if let Some(ability) = card_ability(card) {
                state.turn_stage = match ability {
                    CardAbility::PeekOwn => TurnStage::AbilityPeekOwn,
                    CardAbility::SpyOther => TurnStage::AbilitySpyOther,
                    CardAbility::Swap => TurnStage::AbilitySwap,
                };
                let label = match ability {
                    CardAbility::PeekOwn => "PEEK",
                    CardAbility::SpyOther => "SPY",
                    CardAbility::Swap => "SWAP",
                };
                Ok(vec![
                    GameEvent::public(
                        format!("{name} discarded {card} and triggered {label}!"),
                        SfxCue::AbilityTrigger,
                    )
                    .with_animation(discard_anim),
                ])
            } else {
                let mut events = vec![
                    GameEvent::public(format!("{name} discarded {card}."), SfxCue::CardFlip)
                        .with_animation(discard_anim),
                ];
                events.extend(finish_turn(state));
                Ok(events)
            }
        }
        (TurnStage::DecideDrawnCard, CaboAction::ExchangeDrawn { slot_indices }) => {
            apply_exchange(state, slot_indices, false)
        }
        (TurnStage::PlaceDiscardCard, CaboAction::ExchangeDiscard { slot_indices }) => {
            apply_exchange(state, slot_indices, true)
        }
        (TurnStage::AbilityPeekOwn, CaboAction::UsePeekOwn { slot_index }) => {
            if slot_index >= state.hands[active_idx].len() {
                return Err(GameActionError::InvalidTarget(format!(
                    "slot index {slot_index} out of bounds"
                )));
            }
            let value = state.hands[active_idx][slot_index].value;
            let active_id = state.players[active_idx].id.clone();
            let name = state.players[active_idx].name.clone();
            if let Some(mem) = state.bot_memories.get_mut(&active_id) {
                mem.remember_own(slot_index, value);
            }

            let mut events = vec![
                GameEvent::with_reveal(
                    format!("{name} used PEEK on card #{}.", slot_index + 1),
                    SfxCue::CardFlip,
                    cabo_private_reveal(
                        active_id.clone(),
                        active_id.clone(),
                        slot_index,
                        value,
                        RevealReason::PeekOwn,
                    ),
                )
                .with_animation(platform_core::SceneAnimationHint::SelectCard {
                    zone: platform_core::SceneZone::Hand {
                        player_id: active_id,
                        slot: slot_index,
                    },
                    label: "PEEK".to_owned(),
                }),
            ];
            events.extend(finish_turn(state));
            Ok(events)
        }
        (
            TurnStage::AbilitySpyOther,
            CaboAction::UseSpyOther {
                target_player,
                slot_index,
            },
        ) => {
            let target_idx = player_index(state, &target_player)
                .ok_or_else(|| GameActionError::InvalidTarget("unknown target player".into()))?;
            if target_idx == active_idx {
                return Err(GameActionError::InvalidTarget(
                    "SPY must target another player".into(),
                ));
            }
            if slot_index >= state.hands[target_idx].len() {
                return Err(GameActionError::InvalidTarget(format!(
                    "slot index {slot_index} out of bounds"
                )));
            }

            let value = state.hands[target_idx][slot_index].value;
            let active_id = state.players[active_idx].id.clone();
            let active_name = state.players[active_idx].name.clone();
            let target_name = state.players[target_idx].name.clone();
            if let Some(mem) = state.bot_memories.get_mut(&active_id) {
                mem.remember_other(target_player.clone(), slot_index, value);
            }

            let mut events = vec![
                GameEvent::with_reveal(
                    format!(
                        "{active_name} used SPY on {target_name}'s card #{}.",
                        slot_index + 1
                    ),
                    SfxCue::CardFlip,
                    cabo_private_reveal(
                        active_id,
                        target_player.clone(),
                        slot_index,
                        value,
                        RevealReason::SpyOther,
                    ),
                )
                .with_animation(platform_core::SceneAnimationHint::SelectCard {
                    zone: platform_core::SceneZone::Hand {
                        player_id: target_player,
                        slot: slot_index,
                    },
                    label: "SPY".to_owned(),
                }),
            ];
            events.extend(finish_turn(state));
            Ok(events)
        }
        (
            TurnStage::AbilitySwap,
            CaboAction::UseSwap {
                own_slot,
                target_player,
                target_slot,
            },
        ) => {
            let target_idx = player_index(state, &target_player)
                .ok_or_else(|| GameActionError::InvalidTarget("unknown target player".into()))?;
            if target_idx == active_idx {
                return Err(GameActionError::InvalidTarget(
                    "SWAP must target another player".into(),
                ));
            }
            if own_slot >= state.hands[active_idx].len() {
                return Err(GameActionError::InvalidTarget(format!(
                    "own_slot {own_slot} out of bounds"
                )));
            }
            if target_slot >= state.hands[target_idx].len() {
                return Err(GameActionError::InvalidTarget(format!(
                    "target_slot {target_slot} out of bounds"
                )));
            }

            // Preserve each card's face_up flag per official 2nd Edition rules (do not flip).
            let own_card = state.hands[active_idx][own_slot];
            let target_card = state.hands[target_idx][target_slot];
            state.hands[active_idx][own_slot] = target_card;
            state.hands[target_idx][target_slot] = own_card;

            let active_id = state.players[active_idx].id.clone();
            let active_name = state.players[active_idx].name.clone();
            let target_name = state.players[target_idx].name.clone();

            for (viewer_id, mem) in &mut state.bot_memories {
                if viewer_id == &active_id {
                    mem.apply_swap_as_actor(&target_player, own_slot, target_slot);
                } else {
                    mem.forget_swapped_as_observer(
                        viewer_id,
                        &active_id,
                        own_slot,
                        &target_player,
                        target_slot,
                    );
                }
                // Any card remaining face-up at its new slot is public knowledge.
                if target_card.face_up {
                    if viewer_id == &active_id {
                        mem.remember_own(own_slot, target_card.value);
                    } else {
                        mem.remember_other(active_id.clone(), own_slot, target_card.value);
                    }
                }
                if own_card.face_up {
                    if viewer_id == &target_player {
                        mem.remember_own(target_slot, own_card.value);
                    } else {
                        mem.remember_other(target_player.clone(), target_slot, own_card.value);
                    }
                }
            }

            let mut events = vec![
                GameEvent::public(
                    format!(
                        "{active_name} swapped card #{} with {target_name}'s card #{}.",
                        own_slot + 1,
                        target_slot + 1
                    ),
                    SfxCue::CardSwap,
                )
                .with_animation(platform_core::SceneAnimationHint::SwapCards {
                    a: platform_core::SceneZone::Hand {
                        player_id: active_id.clone(),
                        slot: own_slot,
                    },
                    b: platform_core::SceneZone::Hand {
                        player_id: target_player.clone(),
                        slot: target_slot,
                    },
                }),
            ];
            events.extend(finish_turn(state));
            Ok(events)
        }
        (
            TurnStage::AbilityPeekOwn | TurnStage::AbilitySpyOther | TurnStage::AbilitySwap,
            CaboAction::SkipAbility,
        ) => {
            let name = state.players[active_idx].name.clone();
            let mut events = vec![GameEvent::public(
                format!("{name} skipped the card ability."),
                SfxCue::ButtonTap,
            )];
            events.extend(finish_turn(state));
            Ok(events)
        }
        (stage, _) => Err(GameActionError::InvalidPhase(format!(
            "action not allowed during turn stage {stage:?}"
        ))),
    }
}

fn apply_exchange(
    state: &mut CaboState,
    slot_indices: Vec<usize>,
    from_discard: bool,
) -> Result<Vec<GameEvent>, GameActionError> {
    let active_idx = state.active_player_idx;
    if slot_indices.is_empty() {
        return Err(GameActionError::InvalidPayload(
            "must select at least one card slot".into(),
        ));
    }
    let hand_len = state.hands[active_idx].len();
    let mut unique = BTreeSet::new();
    for &idx in &slot_indices {
        if idx >= hand_len {
            return Err(GameActionError::InvalidTarget(format!(
                "slot index {idx} out of bounds"
            )));
        }
        if !unique.insert(idx) {
            return Err(GameActionError::InvalidPayload(format!(
                "duplicate slot index {idx}"
            )));
        }
    }
    let sorted: Vec<usize> = unique.into_iter().collect();
    let new_card_value = state
        .drawn_card
        .take()
        .ok_or_else(|| GameActionError::InvalidPhase("no drawn card to exchange".into()))?;
    state.drawn_from_discard = false;

    let first_val = state.hands[active_idx][sorted[0]].value;
    let all_match = sorted
        .iter()
        .all(|&idx| state.hands[active_idx][idx].value == first_val);
    let active_id = state.players[active_idx].id.clone();
    let active_name = state.players[active_idx].name.clone();

    let mut events = Vec::new();
    if all_match {
        let insert_at = sorted[0];
        let count = sorted.len();
        for &idx in sorted.iter().rev() {
            let removed = state.hands[active_idx].remove(idx);
            state.discard.push(removed.value);
        }
        state.hands[active_idx].insert(
            insert_at,
            CardState {
                value: new_card_value,
                face_up: from_discard,
            },
        );

        for (viewer_id, mem) in &mut state.bot_memories {
            let is_self = viewer_id == &active_id;
            let known_new = (is_self || from_discard).then_some(new_card_value);
            mem.remap_after_match_exchange(&active_id, is_self, &sorted, insert_at, known_new);
        }

        let source = if from_discard {
            format!("the discard {new_card_value}")
        } else {
            "a drawn card".into()
        };
        let card_word = if count == 1 { "card" } else { "matching cards" };
        events.push(
            GameEvent::public(
                format!("{active_name} exchanged {count} {card_word} ({first_val}) for {source}."),
                SfxCue::CardSwap,
            )
            .with_animations(vec![
                platform_core::SceneAnimationHint::MoveCard {
                    from: platform_core::SceneZone::Hand {
                        player_id: active_id.clone(),
                        slot: insert_at,
                    },
                    to: platform_core::SceneZone::Discard,
                    card_key: format!("rank_{first_val}"),
                    face_up: true,
                    count: count.min(u8::MAX as usize) as u8,
                },
                platform_core::SceneAnimationHint::MoveCard {
                    from: platform_core::SceneZone::Drawn,
                    to: platform_core::SceneZone::Hand {
                        player_id: active_id.clone(),
                        slot: insert_at,
                    },
                    card_key: if from_discard {
                        format!("rank_{new_card_value}")
                    } else {
                        "back".to_owned()
                    },
                    face_up: from_discard,
                    count: 1,
                },
            ]),
        );
    } else {
        // Mismatch: slid cards return face-up; drawn card appends to end (face-down for deck, face-up for discard).
        for &idx in &sorted {
            state.hands[active_idx][idx].face_up = true;
            let val = state.hands[active_idx][idx].value;
            for (viewer_id, mem) in &mut state.bot_memories {
                if viewer_id == &active_id {
                    mem.remember_own(idx, val);
                } else {
                    mem.remember_other(active_id.clone(), idx, val);
                }
            }
        }

        let appended_idx = state.hands[active_idx].len();
        state.hands[active_idx].push(CardState {
            value: new_card_value,
            face_up: from_discard,
        });
        for (viewer_id, mem) in &mut state.bot_memories {
            if viewer_id == &active_id {
                mem.remember_own(appended_idx, new_card_value);
            } else if from_discard {
                mem.remember_other(active_id.clone(), appended_idx, new_card_value);
            }
        }

        let extra_penalty = if sorted.len() >= 3 && !state.deck.is_empty() {
            if let Some(penalty_card) = state.deck.pop() {
                state.hands[active_idx].push(CardState {
                    value: penalty_card,
                    face_up: false,
                });
                true
            } else {
                false
            }
        } else {
            false
        };

        if extra_penalty {
            events.push(GameEvent::public(
                format!(
                    "Mismatch! {active_name}'s {} cards stay face-up, plus the drawn card and 1 penalty card!",
                    sorted.len()
                ),
                SfxCue::Penalty,
            ));
        } else {
            events.push(GameEvent::public(
                format!(
                    "Mismatch! {active_name}'s {} cards stay face-up and the drawn card was added.",
                    sorted.len()
                ),
                SfxCue::Penalty,
            ));
        }
    }

    events.extend(finish_turn(state));
    Ok(events)
}

fn advance_after_cabo_call(state: &mut CaboState) -> Vec<GameEvent> {
    state.turns_completed = state.turns_completed.saturating_add(1);
    state.active_player_idx = (state.active_player_idx + 1) % state.players.len();
    state.turn_stage = TurnStage::ChooseAction;
    state.drawn_card = None;
    state.drawn_from_discard = false;

    if state.deck.is_empty() {
        return end_round(state, true);
    }

    let next_name = &state.players[state.active_player_idx].name;
    vec![GameEvent::public(
        format!(
            "{next_name}'s turn ({} final turn(s) left).",
            state.final_turns_left
        ),
        SfxCue::ButtonTap,
    )]
}

fn finish_turn(state: &mut CaboState) -> Vec<GameEvent> {
    state.turns_completed = state.turns_completed.saturating_add(1);
    state.active_player_idx = (state.active_player_idx + 1) % state.players.len();
    state.turn_stage = TurnStage::ChooseAction;
    state.drawn_card = None;
    state.drawn_from_discard = false;

    if state.cabo_caller_idx.is_some() {
        state.final_turns_left = state.final_turns_left.saturating_sub(1);
        if state.final_turns_left == 0 {
            return end_round(state, false);
        }
    }

    if state.deck.is_empty() {
        return end_round(state, true);
    }

    Vec::new()
}

fn is_kamikaze(hand: &[CardState]) -> bool {
    if hand.len() != 4 {
        return false;
    }
    let mut vals = [hand[0].value, hand[1].value, hand[2].value, hand[3].value];
    vals.sort_unstable();
    vals == [12, 12, 13, 13]
}

fn end_round(state: &mut CaboState, deck_depleted: bool) -> Vec<GameEvent> {
    // Reveal every card at round end.
    for hand in &mut state.hands {
        for card in hand {
            card.face_up = true;
        }
    }

    let count = state.players.len();
    let raw_sums: Vec<u16> = state
        .hands
        .iter()
        .map(|h| h.iter().map(|c| c.value as u16).sum())
        .collect();

    let kamikaze_idx = if state.rules.kamikaze_enabled {
        state.hands.iter().position(|h| is_kamikaze(h))
    } else {
        None
    };

    let mut round_deltas = raw_sums.clone();
    let mut cabo_success = None;
    let mut events = Vec::new();

    if let Some(k_idx) = kamikaze_idx {
        for (i, delta) in round_deltas.iter_mut().enumerate() {
            *delta = if i == k_idx { 0 } else { 50 };
        }
        let name = &state.players[k_idx].name;
        events.push(GameEvent::public(
            format!("KAMIKAZE! {name} held [12, 12, 13, 13] — 0 points for {name}, 50 for everyone else!"),
            SfxCue::Kamikaze,
        ));
    } else if let Some(c_idx) = state.cabo_caller_idx {
        let min_sum = raw_sums.iter().copied().min().unwrap_or(0);
        if raw_sums[c_idx] == min_sum {
            cabo_success = Some(true);
            round_deltas[c_idx] = 0;
        } else {
            cabo_success = Some(false);
            round_deltas[c_idx] = raw_sums[c_idx].saturating_add(state.rules.cabo_fail_penalty);
        }
    }

    let min_delta = round_deltas.iter().copied().min().unwrap_or(0);
    let mut player_results = Vec::with_capacity(count);
    for (idx, player) in state.players.iter().enumerate() {
        let delta = round_deltas[idx];
        state.last_round_scores[idx] = delta;
        let mut new_total = state.total_scores[idx].saturating_add(delta);
        let mut reset_triggered = false;

        if state.rules.exact_reset_enabled
            && state.rules.end_mode == CaboEndMode::ScoreLimit
            && new_total == state.rules.target_score
            && state.resets_used[idx] < state.rules.max_resets_per_game
        {
            new_total = state.rules.exact_reset_target;
            state.resets_used[idx] = state.resets_used[idx].saturating_add(1);
            reset_triggered = true;
        }

        state.total_scores[idx] = new_total;
        player_results.push(PlayerRoundResult {
            player_id: player.id.clone(),
            name: player.name.clone(),
            cards: state.hands[idx].iter().map(|c| c.value).collect(),
            raw_sum: raw_sums[idx],
            round_delta: delta,
            reset_triggered,
            new_total,
            is_winner: delta == min_delta,
        });
    }

    state.last_round_summary = Some(RoundSummary {
        round_number: state.round_number,
        cabo_caller: state.cabo_caller_idx.map(|i| state.players[i].id.clone()),
        cabo_success,
        kamikaze_player: kamikaze_idx.map(|i| state.players[i].id.clone()),
        deck_depleted,
        player_results,
    });

    let game_over = match state.rules.end_mode {
        CaboEndMode::ScoreLimit => state
            .total_scores
            .iter()
            .any(|&score| score > state.rules.target_score),
        CaboEndMode::FixedRounds => state.round_number >= state.rules.fixed_rounds as u16,
    };

    if game_over {
        state.phase = CaboPhase::GameOver;
        state.winner_ids = compute_match_winners(state);
        let winner_names: Vec<&str> = state
            .players
            .iter()
            .filter(|p| state.winner_ids.contains(&p.id))
            .map(|p| p.name.as_str())
            .collect();
        events.push(GameEvent::public(
            format!("Match over! Winner: {}.", winner_names.join(" & ")),
            SfxCue::Victory,
        ));
    } else {
        state.phase = CaboPhase::RoundEnd;
        let reason = if deck_depleted {
            "Deck depleted!"
        } else {
            "Round complete!"
        };
        events.push(GameEvent::public(
            format!("{reason} Round {} scores are in.", state.round_number),
            SfxCue::RoundEnd,
        ));
    }

    events
}

fn compute_match_winners(state: &CaboState) -> Vec<PlayerId> {
    let min_total = state.total_scores.iter().copied().min().unwrap_or(0);
    let min_last_round = state
        .players
        .iter()
        .enumerate()
        .filter(|(i, _)| state.total_scores[*i] == min_total)
        .map(|(i, _)| state.last_round_scores[i])
        .min()
        .unwrap_or(0);

    state
        .players
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            state.total_scores[*i] == min_total && state.last_round_scores[*i] == min_last_round
        })
        .map(|(_, p)| p.id.clone())
        .collect()
}

fn cabo_accent_hex(value: u8) -> &'static str {
    match value {
        0 => "#ffd43b",
        1..=6 => "#22b8cf",
        7 | 8 => "#38d9a9",
        9 | 10 => "#845ef7",
        11 | 12 => "#ff4d9e",
        13 => "#ff5757",
        _ => "#4c6ef5",
    }
}

fn cabo_scene_card(value: u8, face_up: bool, owner_id: Option<PlayerId>) -> SceneCard {
    if !face_up {
        return SceneCard::face_down(owner_id);
    }
    let sublabel = match value {
        0 => Some("CROWN".to_owned()),
        7 | 8 => Some("PEEK".to_owned()),
        9 | 10 => Some("SPY".to_owned()),
        11 | 12 => Some("SWAP".to_owned()),
        13 => Some("RISK 13".to_owned()),
        _ => None,
    };
    SceneCard::face_up(
        format!("rank_{value}"),
        value.to_string(),
        sublabel,
        cabo_accent_hex(value),
        owner_id,
    )
}

fn cabo_private_reveal(
    recipient: PlayerId,
    owner_id: PlayerId,
    slot_index: usize,
    value: u8,
    reason: RevealReason,
) -> PrivateRevealEvent {
    let (title, subtitle) = match reason {
        RevealReason::InitialPeek => (
            "Initial Peek".to_owned(),
            format!("Your Card #{} — hold to reveal", slot_index + 1),
        ),
        RevealReason::PeekOwn => (
            "PEEK Ability".to_owned(),
            format!("Your Card #{} — hold to reveal", slot_index + 1),
        ),
        RevealReason::SpyOther => (
            "SPY Ability".to_owned(),
            format!("Opponent Card #{} — hold to reveal", slot_index + 1),
        ),
        _ => ("Card Reveal".to_owned(), "Hold to reveal".to_owned()),
    };
    let sublabel = match value {
        0 => Some("CROWN".to_owned()),
        7 | 8 => Some("PEEK".to_owned()),
        9 | 10 => Some("SPY".to_owned()),
        11 | 12 => Some("SWAP".to_owned()),
        13 => Some("RISK 13".to_owned()),
        _ => None,
    };
    PrivateRevealEvent {
        recipient,
        title,
        subtitle,
        cards: vec![RevealedCard {
            card_key: format!("rank_{value}"),
            label: value.to_string(),
            sublabel,
            accent_hex: cabo_accent_hex(value).to_owned(),
            numeric_value: Some(value),
            owner_id: Some(owner_id),
            slot_index: Some(slot_index),
        }],
        reason,
    }
}
