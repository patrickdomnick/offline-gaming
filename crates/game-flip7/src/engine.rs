use crate::bot::bot_decide;
use crate::rules::{Flip7EndMode, Flip7Rules, GAME_ID, built_in_presets, rule_schema};
use crate::types::{
    ActionKind, CardView, Flip7Action, Flip7Card, Flip7Phase, Flip7PlayerView, Flip7SeatView,
    Flip7TvView, ModifierKind, PendingActionView, PlayerRoundResult, PlayerRoundStatus,
    RoundSummary, descriptor_card_keys,
};
use platform_core::{
    GameActionError, GameDescriptor, GameEvent, GameModule, PlayerId, PlayerInfo, RuleValue,
    SceneCard, SceneSeat, SceneStanding, SeatCardLayout, SfxCue, TableSceneSpec,
};
use rand::SeedableRng;
use rand::seq::SliceRandom;
use rand_chacha::ChaCha8Rng;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Minimum and maximum seats supported by Flip 7.
pub const MIN_PLAYERS: usize = 2;
pub const MAX_PLAYERS: usize = 8;

/// Number of distinct Number cards needed to trigger an instant Flip 7 round win.
pub const FLIP7_TARGET_COUNT: usize = 7;

/// Internal pending resolution step queued while resolving initial deal, turns, and Flip Three.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueuedStep {
    InitialDealCard { player_idx: usize },
    ChooseActionTarget { source_idx: usize, card: Flip7Card },
    AdvanceTurnAfter { turn_owner_idx: usize },
}

/// Active action-target choice currently awaiting `AssignActionTarget`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingActionState {
    pub source_idx: usize,
    pub card: Flip7Card,
    pub action: ActionKind,
    pub valid_target_indices: Vec<usize>,
}

/// Detailed round-score calculation breakdown for a single player's row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScoreBreakdown {
    pub number_sum: u16,
    pub has_x2: bool,
    pub plus_modifier_sum: u16,
    pub distinct_numbers: usize,
    pub flip7_bonus: u16,
    pub total: u16,
}

/// Complete authoritative state for a Flip 7 match.
#[derive(Debug, Clone)]
pub struct Flip7State {
    pub rules: Flip7Rules,
    pub players: Vec<PlayerInfo>,
    pub phase: Flip7Phase,
    pub round_number: u16,
    pub deck: Vec<Flip7Card>,
    pub discard: Vec<Flip7Card>,
    pub hands: Vec<Vec<Flip7Card>>,
    pub statuses: Vec<PlayerRoundStatus>,
    pub frozen: Vec<bool>,
    pub total_scores: Vec<u16>,
    pub last_round_scores: Vec<u16>,
    pub start_player_idx: usize,
    pub active_player_idx: usize,
    pub pending_action: Option<PendingActionState>,
    pub pending_queue: VecDeque<QueuedStep>,
    pub flip7_player_idx: Option<usize>,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
    pub rng: ChaCha8Rng,
}

/// Builds the official 94-card Flip 7 deck:
/// - 79 Number cards: one `0`, one `1`, two `2`s, ..., twelve `12`s.
/// - 6 Modifier cards: `+2`, `+4`, `+6`, `+8`, `+10`, `x2`.
/// - 9 Action cards: 3 `freeze`, 3 `flip_three`, 3 `second_chance`.
pub fn build_standard_deck() -> Vec<Flip7Card> {
    let mut deck = Vec::with_capacity(94);
    deck.push(Flip7Card::Number(0));
    for value in 1..=12u8 {
        for _ in 0..value {
            deck.push(Flip7Card::Number(value));
        }
    }
    for modifier in ModifierKind::ALL {
        deck.push(Flip7Card::Modifier(modifier));
    }
    for action in ActionKind::ALL {
        for _ in 0..3 {
            deck.push(Flip7Card::Action(action));
        }
    }
    debug_assert_eq!(deck.len(), 94);
    deck
}

/// Computes the exact official Flip 7 score for a player's row:
/// `sum(number_cards) * (2 if has_x2 else 1) + sum(plus_modifiers) + (flip7_bonus if 7 distinct numbers)`.
/// Busted players always score `0`.
pub fn calculate_hand_score(
    cards: &[Flip7Card],
    busted: bool,
    flip7_bonus_value: u16,
) -> ScoreBreakdown {
    let mut unique_numbers = BTreeSet::new();
    let mut number_sum: u16 = 0;
    let mut has_x2 = false;
    let mut plus_modifier_sum: u16 = 0;

    for &card in cards {
        match card {
            Flip7Card::Number(n) => {
                unique_numbers.insert(n);
                number_sum = number_sum.saturating_add(u16::from(n));
            }
            Flip7Card::Modifier(ModifierKind::Times2) => has_x2 = true,
            Flip7Card::Modifier(m) => {
                plus_modifier_sum = plus_modifier_sum.saturating_add(m.plus_value());
            }
            Flip7Card::Action(_) => {}
        }
    }

    let distinct_numbers = unique_numbers.len();
    if busted {
        return ScoreBreakdown {
            number_sum,
            has_x2,
            plus_modifier_sum,
            distinct_numbers,
            flip7_bonus: 0,
            total: 0,
        };
    }

    let multiplier = if has_x2 { 2 } else { 1 };
    let flip7_bonus = if distinct_numbers >= FLIP7_TARGET_COUNT {
        flip7_bonus_value
    } else {
        0
    };
    let total = number_sum
        .saturating_mul(multiplier)
        .saturating_add(plus_modifier_sum)
        .saturating_add(flip7_bonus);

    ScoreBreakdown {
        number_sum,
        has_x2,
        plus_modifier_sum,
        distinct_numbers,
        flip7_bonus,
        total,
    }
}

/// Counts distinct Number cards currently in `cards`.
pub fn count_distinct_numbers(cards: &[Flip7Card]) -> usize {
    let mut seen = [false; 13];
    let mut count = 0;
    for &card in cards {
        if let Flip7Card::Number(n) = card
            && let Some(slot) = seen.get_mut(usize::from(n))
            && !*slot
        {
            *slot = true;
            count += 1;
        }
    }
    count
}

/// Returns `true` if `cards` contains at least one `Second Chance`.
pub fn has_second_chance(cards: &[Flip7Card]) -> bool {
    cards.contains(&Flip7Card::Action(ActionKind::SecondChance))
}

/// Returns `true` if `cards` contains `ModifierKind::Times2`.
pub fn has_times_two(cards: &[Flip7Card]) -> bool {
    cards.contains(&Flip7Card::Modifier(ModifierKind::Times2))
}

/// Returns `true` if `cards` contains `Flip7Card::Number(value)`.
pub fn has_number(cards: &[Flip7Card], value: u8) -> bool {
    cards.contains(&Flip7Card::Number(value))
}

/// Unit plugin implementing [`GameModule`] for Flip 7.
#[derive(Debug, Default, Clone, Copy)]
pub struct Flip7Game;

impl GameModule for Flip7Game {
    type State = Flip7State;
    type Action = Flip7Action;
    type PlayerView = Flip7PlayerView;
    type TvView = Flip7TvView;

    fn descriptor(&self) -> GameDescriptor {
        GameDescriptor {
            id: GAME_ID.into(),
            name: "Flip 7".into(),
            tagline: "Press your luck to flip seven unique cards without busting.".into(),
            min_players: MIN_PLAYERS,
            max_players: MAX_PLAYERS,
            rule_schema: rule_schema(),
            default_rules: Flip7Rules::default().to_map(),
            built_in_presets: built_in_presets(),
            card_keys: descriptor_card_keys(),
        }
    }

    fn validate_rules(&self, rules: &BTreeMap<String, RuleValue>) -> Result<(), String> {
        Flip7Rules::from_map(rules).map(|_| ())
    }

    fn new_match(
        &self,
        players: &[PlayerInfo],
        rules: &BTreeMap<String, RuleValue>,
        seed: u64,
    ) -> Result<Self::State, String> {
        if players.len() < MIN_PLAYERS || players.len() > MAX_PLAYERS {
            return Err(format!(
                "Flip 7 requires {MIN_PLAYERS}..={MAX_PLAYERS} players, got {}",
                players.len()
            ));
        }

        let parsed_rules = Flip7Rules::from_map(rules)?;
        let count = players.len();
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let mut deck = build_standard_deck();
        deck.shuffle(&mut rng);

        let mut state = Flip7State {
            rules: parsed_rules,
            players: players.to_vec(),
            phase: Flip7Phase::Playing,
            round_number: 1,
            deck,
            discard: Vec::new(),
            hands: vec![Vec::new(); count],
            statuses: vec![PlayerRoundStatus::Active; count],
            frozen: vec![false; count],
            total_scores: vec![0; count],
            last_round_scores: vec![0; count],
            start_player_idx: 0,
            active_player_idx: 0,
            pending_action: None,
            pending_queue: VecDeque::new(),
            flip7_player_idx: None,
            last_round_summary: None,
            winner_ids: Vec::new(),
            rng,
        };

        enqueue_initial_deal(&mut state);
        let _ = drive_queue(&mut state);
        Ok(state)
    }

    fn apply_action(
        &self,
        state: &mut Self::State,
        player_id: &PlayerId,
        action: Self::Action,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        if state.phase == Flip7Phase::RoundEnd {
            return Err(GameActionError::InvalidPhase(
                "round has ended; start the next round".into(),
            ));
        }
        if state.phase == Flip7Phase::GameOver {
            return Err(GameActionError::InvalidPhase(
                "match is already over".into(),
            ));
        }

        let actor_idx = player_index(state, player_id)
            .ok_or_else(|| GameActionError::InvalidTarget("unknown player seat".into()))?;

        if let Some(pending) = state.pending_action.clone() {
            if actor_idx != pending.source_idx {
                return Err(GameActionError::NotYourTurn);
            }
            match action {
                Flip7Action::AssignActionTarget { target_player } => {
                    let target_idx = player_index(state, &target_player).ok_or_else(|| {
                        GameActionError::InvalidTarget("unknown target player".into())
                    })?;
                    if !pending.valid_target_indices.contains(&target_idx) {
                        return Err(GameActionError::InvalidTarget(format!(
                            "player '{}' is not a valid target for {}",
                            state.players[target_idx].name,
                            pending.action.label()
                        )));
                    }

                    state.pending_action = None;
                    let mut events = resolve_assigned_action(state, pending, target_idx);
                    events.extend(drive_queue(state));
                    Ok(events)
                }
                _ => Err(GameActionError::InvalidPhase(format!(
                    "must assign target for {} first",
                    pending.action.label()
                ))),
            }
        } else {
            if actor_idx != state.active_player_idx {
                return Err(GameActionError::NotYourTurn);
            }
            if state.statuses[actor_idx] != PlayerRoundStatus::Active {
                return Err(GameActionError::InvalidPhase(
                    "you are no longer active in this round".into(),
                ));
            }

            match action {
                Flip7Action::Hit => {
                    let mut events = resolve_hit(state, actor_idx);
                    events.extend(drive_queue(state));
                    Ok(events)
                }
                Flip7Action::Stay => {
                    state.statuses[actor_idx] = PlayerRoundStatus::Stayed;
                    let score = calculate_hand_score(
                        &state.hands[actor_idx],
                        false,
                        state.rules.flip7_bonus,
                    )
                    .total;
                    let name = state.players[actor_idx].name.clone();
                    let mut events = vec![GameEvent::public(
                        format!("{name} stayed and banked {score} pts."),
                        SfxCue::ButtonTap,
                    )];
                    if all_players_exited(state) {
                        events.extend(end_round(state, None));
                    } else {
                        state.pending_queue.push_back(QueuedStep::AdvanceTurnAfter {
                            turn_owner_idx: actor_idx,
                        });
                        events.extend(drive_queue(state));
                    }
                    Ok(events)
                }
                Flip7Action::AssignActionTarget { .. } => Err(GameActionError::InvalidPhase(
                    "no pending action card to assign".into(),
                )),
            }
        }
    }

    fn start_next_round(
        &self,
        state: &mut Self::State,
        seed: u64,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        if state.phase != Flip7Phase::RoundEnd {
            return Err(GameActionError::InvalidPhase(
                "can only start next round from round_end phase".into(),
            ));
        }

        // Sweep previous round's table cards into discard so all 94 cards remain conserved.
        for hand in &mut state.hands {
            state.discard.append(hand);
        }
        sweep_pending_to_discard(state);

        let count = state.players.len();
        state.rng = ChaCha8Rng::seed_from_u64(seed);
        state.round_number = state.round_number.saturating_add(1);
        state.statuses = vec![PlayerRoundStatus::Active; count];
        state.frozen = vec![false; count];
        state.start_player_idx = (state.start_player_idx + 1) % count;
        state.active_player_idx = state.start_player_idx;
        state.flip7_player_idx = None;
        state.phase = Flip7Phase::Playing;

        let starter_name = state.players[state.start_player_idx].name.clone();
        let mut events = vec![GameEvent::public(
            format!(
                "Round {} begins! Dealing from {starter_name}.",
                state.round_number
            ),
            SfxCue::CardDeal,
        )];

        enqueue_initial_deal(state);
        events.extend(drive_queue(state));
        Ok(events)
    }

    fn project_for_player(
        &self,
        state: &Self::State,
        viewer: Option<&PlayerId>,
    ) -> Self::PlayerView {
        let pending_action = build_pending_action_view(state);
        let active_player_id = state.players[state.active_player_idx].id.clone();

        let is_active_viewer = viewer.is_some_and(|v| v == &active_player_id);
        let must_assign_target =
            state.phase == Flip7Phase::Playing && is_active_viewer && pending_action.is_some();
        let can_act_normally = state.phase == Flip7Phase::Playing
            && is_active_viewer
            && pending_action.is_none()
            && state.statuses[state.active_player_idx] == PlayerRoundStatus::Active;
        let valid_target_ids = if must_assign_target {
            pending_action
                .as_ref()
                .map(|p| p.valid_target_ids.clone())
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        Flip7PlayerView {
            phase: state.phase,
            round_number: state.round_number,
            rules: state.rules.clone(),
            deck_count: state.deck.len(),
            discard_count: state.discard.len(),
            discard_top: state.discard.last().copied().map(CardView::from_card),
            active_player_id,
            pending_action,
            queued_action_count: count_queued_actions(&state.pending_queue),
            players: build_seat_views(state),
            viewer_id: viewer.cloned(),
            can_hit: can_act_normally,
            can_stay: can_act_normally,
            must_assign_target,
            valid_target_ids,
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_for_tv(&self, state: &Self::State) -> Self::TvView {
        Flip7TvView {
            phase: state.phase,
            round_number: state.round_number,
            rules: state.rules.clone(),
            deck_count: state.deck.len(),
            discard_count: state.discard.len(),
            discard_top: state.discard.last().copied().map(CardView::from_card),
            active_player_id: state.players[state.active_player_idx].id.clone(),
            pending_action: build_pending_action_view(state),
            queued_action_count: count_queued_actions(&state.pending_queue),
            players: build_seat_views(state),
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_table_scene(&self, state: &Self::State) -> TableSceneSpec {
        let phase_label = match state.phase {
            Flip7Phase::Playing => {
                if let Some(pending) = &state.pending_action {
                    format!("ASSIGN {}", pending.action.label())
                } else {
                    "HIT OR STAY".to_owned()
                }
            }
            Flip7Phase::RoundEnd => "ROUND END".to_owned(),
            Flip7Phase::GameOver => "GAME OVER".to_owned(),
        };

        let (banner_text, banner_accent_hex) = match state.phase {
            Flip7Phase::Playing => {
                if let Some(pending) = &state.pending_action {
                    let source = &state.players[pending.source_idx].name;
                    (
                        Some(format!(
                            "{source}: pick a target for {}!",
                            pending.action.label()
                        )),
                        Some(pending.card.accent_hex().to_owned()),
                    )
                } else {
                    (None, None)
                }
            }
            Flip7Phase::RoundEnd => {
                if let Some(idx) = state.flip7_player_idx {
                    let name = &state.players[idx].name;
                    (
                        Some(format!(
                            "{name} hit FLIP 7! (+{} bonus)",
                            state.rules.flip7_bonus
                        )),
                        Some("#ffd43b".to_owned()),
                    )
                } else {
                    (None, None)
                }
            }
            Flip7Phase::GameOver => {
                let winners: Vec<&str> = state
                    .players
                    .iter()
                    .filter(|p| state.winner_ids.contains(&p.id))
                    .map(|p| p.name.as_str())
                    .collect();
                (
                    Some(format!("{} wins!", winners.join(" & "))),
                    Some("#ffd43b".to_owned()),
                )
            }
        };

        let center_cards = state
            .pending_action
            .as_ref()
            .map(|pending| {
                vec![flip7_scene_card(
                    pending.card,
                    Some(state.players[pending.source_idx].id.clone()),
                )]
            })
            .unwrap_or_default();

        let seats: Vec<platform_core::SceneSeat> = state
            .players
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let status = state.statuses[idx];
                let is_active =
                    state.phase == Flip7Phase::Playing && idx == state.active_player_idx;
                let is_highlighted = status == PlayerRoundStatus::FlipSeven
                    || state
                        .pending_action
                        .as_ref()
                        .is_some_and(|pending| pending.valid_target_indices.contains(&idx));
                let status_badge = if state.frozen[idx] && status == PlayerRoundStatus::Stayed {
                    Some("FROZEN".to_owned())
                } else {
                    match status {
                        PlayerRoundStatus::Active => None,
                        PlayerRoundStatus::Stayed => Some("STAYED".to_owned()),
                        PlayerRoundStatus::Busted => Some("BUSTED".to_owned()),
                        PlayerRoundStatus::FlipSeven => Some("FLIP 7!".to_owned()),
                    }
                };
                let distinct_nums =
                    calculate_hand_score(&state.hands[idx], false, state.rules.flip7_bonus)
                        .distinct_numbers;
                let score_label = if state.phase == Flip7Phase::Playing {
                    if status == PlayerRoundStatus::Busted {
                        format!("{} pts · BUST", state.total_scores[idx])
                    } else {
                        let live =
                            calculate_hand_score(&state.hands[idx], false, state.rules.flip7_bonus)
                                .total;
                        format!(
                            "{} pts (+{live}) · {distinct_nums}/7",
                            state.total_scores[idx]
                        )
                    }
                } else {
                    format!("{} pts", state.total_scores[idx])
                };

                let cards = state.hands[idx]
                    .iter()
                    .map(|&card| flip7_scene_card(card, Some(p.id.clone())))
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
                    score_label,
                    layout: SeatCardLayout::Row,
                    cards,
                }
            })
            .collect();

        let mut standings = if let Some(summary) = &state.last_round_summary {
            summary
                .player_results
                .iter()
                .map(|r| {
                    let badge = match r.status {
                        PlayerRoundStatus::FlipSeven => "FLIP 7!".to_owned(),
                        PlayerRoundStatus::Busted => "BUSTED".to_owned(),
                        PlayerRoundStatus::Stayed => "STAYED".to_owned(),
                        PlayerRoundStatus::Active => String::new(),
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
                        delta_label: format!("+{}", r.round_score),
                        badge,
                        is_winner: state.winner_ids.contains(&r.player_id) || r.is_winner,
                    }
                })
                .collect::<Vec<_>>()
        } else {
            state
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
                .collect()
        };
        standings.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.name.cmp(&b.name)));

        let rule_summary = match state.rules.end_mode {
            Flip7EndMode::ScoreLimit => format!(
                "First to {} pts | Flip 7 Bonus: +{} | Self-Target: {}",
                state.rules.target_score,
                state.rules.flip7_bonus,
                if state.rules.allow_self_target_actions {
                    "On"
                } else {
                    "Off"
                }
            ),
            Flip7EndMode::FixedRounds => format!(
                "Fixed Rounds: {} | Flip 7 Bonus: +{} | Self-Target: {}",
                state.rules.fixed_rounds,
                state.rules.flip7_bonus,
                if state.rules.allow_self_target_actions {
                    "On"
                } else {
                    "Off"
                }
            ),
        };

        let discard_top = state
            .discard
            .last()
            .copied()
            .map(|card| flip7_scene_card(card, None));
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

        let show_podium = matches!(state.phase, Flip7Phase::RoundEnd | Flip7Phase::GameOver);
        let max_unique = state
            .hands
            .iter()
            .enumerate()
            .filter(|(i, _)| state.statuses[*i] == PlayerRoundStatus::Active)
            .map(|(_, h)| calculate_hand_score(h, false, state.rules.flip7_bonus).distinct_numbers)
            .max()
            .unwrap_or(0);
        let stage_mode = if show_podium {
            platform_core::StageMode::RoundPodium
        } else if state.pending_action.is_some() {
            platform_core::StageMode::DuelFocus
        } else {
            platform_core::StageMode::EscalationLane
        };
        let tension_level = match max_unique {
            0..=2 => 18,
            3 => 36,
            4 => 56,
            5 => 76,
            _ => 95,
        };
        TableSceneSpec {
            game_id: GAME_ID.to_owned(),
            game_title: "Flip 7".to_owned(),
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
            can_next_round: state.phase == Flip7Phase::RoundEnd,
            match_over: state.phase == Flip7Phase::GameOver,
            rule_summary,
            current_player_id: current_player_id.clone(),
            next_player_id,
            turn_direction: platform_core::TurnDirection::Clockwise,
            stage_mode,
            tension_level,
            focus_player_id: current_player_id,
            show_direction_ring: false,
            ..TableSceneSpec::default()
        }
    }

    fn is_match_over(&self, state: &Self::State) -> bool {
        state.phase == Flip7Phase::GameOver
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

fn player_index(state: &Flip7State, player_id: &PlayerId) -> Option<usize> {
    state.players.iter().position(|p| &p.id == player_id)
}

fn all_players_exited(state: &Flip7State) -> bool {
    state
        .statuses
        .iter()
        .all(|&s| s != PlayerRoundStatus::Active)
}

fn enqueue_initial_deal(state: &mut Flip7State) {
    state.pending_action = None;
    state.pending_queue.clear();
    let count = state.players.len();
    for offset in 0..count {
        let player_idx = (state.start_player_idx + offset) % count;
        state
            .pending_queue
            .push_back(QueuedStep::InitialDealCard { player_idx });
    }
}

fn draw_card(state: &mut Flip7State) -> Option<(Flip7Card, Option<GameEvent>)> {
    let mut reshuffle_event = None;
    if state.deck.is_empty() && !state.discard.is_empty() {
        let count = state.discard.len();
        state.deck.append(&mut state.discard);
        state.deck.shuffle(&mut state.rng);
        reshuffle_event = Some(GameEvent::public(
            format!("Reshuffled {count} discarded cards into a fresh draw deck!"),
            SfxCue::CardDeal,
        ));
    }
    let card = state.deck.pop()?;
    Some((card, reshuffle_event))
}

fn valid_targets_for(state: &Flip7State, source_idx: usize, action: ActionKind) -> Vec<usize> {
    let count = state.players.len();
    let mut targets = Vec::new();
    for offset in 0..count {
        let idx = (source_idx + offset) % count;
        if state.statuses[idx] != PlayerRoundStatus::Active {
            continue;
        }
        match action {
            ActionKind::SecondChance => {
                if idx != source_idx && !has_second_chance(&state.hands[idx]) {
                    targets.push(idx);
                }
            }
            ActionKind::Freeze | ActionKind::FlipThree => {
                if state.rules.allow_self_target_actions || idx != source_idx {
                    targets.push(idx);
                }
            }
        }
    }
    targets
}

fn push_deferred_front(
    queue: &mut VecDeque<QueuedStep>,
    source_idx: usize,
    deferred: Vec<Flip7Card>,
) {
    for card in deferred.into_iter().rev() {
        queue.push_front(QueuedStep::ChooseActionTarget { source_idx, card });
    }
}

fn resolve_hit(state: &mut Flip7State, player_idx: usize) -> Vec<GameEvent> {
    let mut events = Vec::new();
    let Some((card, reshuffle)) = draw_card(state) else {
        events.extend(end_round(state, None));
        return events;
    };
    if let Some(ev) = reshuffle {
        events.push(ev);
    }

    let (mut card_events, deferred_action, flip7_hit) =
        apply_drawn_card(state, player_idx, card, false);
    events.append(&mut card_events);

    if flip7_hit {
        events.extend(end_round(state, Some(player_idx)));
        return events;
    }

    if all_players_exited(state) {
        if let Some(action_card) = deferred_action {
            state.discard.push(action_card);
        }
        events.extend(end_round(state, None));
        return events;
    }

    state.pending_queue.push_back(QueuedStep::AdvanceTurnAfter {
        turn_owner_idx: player_idx,
    });
    if let Some(action_card) = deferred_action {
        state
            .pending_queue
            .push_front(QueuedStep::ChooseActionTarget {
                source_idx: player_idx,
                card: action_card,
            });
    }
    events
}

/// Applies a single drawn card to `player_idx`.
/// Returns `(events, deferred_action_to_assign, triggered_flip7)`.
fn apply_drawn_card(
    state: &mut Flip7State,
    player_idx: usize,
    card: Flip7Card,
    in_flip_three: bool,
) -> (Vec<GameEvent>, Option<Flip7Card>, bool) {
    let name = state.players[player_idx].name.clone();
    let mut events = Vec::new();

    match card {
        Flip7Card::Number(n) => {
            if has_number(&state.hands[player_idx], n) {
                if let Some(sc_pos) = state.hands[player_idx]
                    .iter()
                    .position(|&c| c == Flip7Card::Action(ActionKind::SecondChance))
                {
                    let sc = state.hands[player_idx].remove(sc_pos);
                    state.discard.push(sc);
                    state.discard.push(card);
                    events.push(GameEvent::public(
                        format!("{name} drew a duplicate {n} — saved by Second Chance!"),
                        SfxCue::AbilityTrigger,
                    ));
                    (events, None, false)
                } else {
                    state.hands[player_idx].push(card);
                    state.statuses[player_idx] = PlayerRoundStatus::Busted;
                    events.push(
                        GameEvent::public(
                            format!("{name} drew a duplicate {n} and BUSTED!"),
                            SfxCue::Bust,
                        )
                        .with_animation(
                            platform_core::SceneAnimationHint::MoveCard {
                                from: platform_core::SceneZone::Deck,
                                to: platform_core::SceneZone::Hand {
                                    player_id: state.players[player_idx].id.clone(),
                                    slot: state.hands[player_idx].len().saturating_sub(1),
                                },
                                card_key: card.card_key(),
                                face_up: true,
                                count: 1,
                            },
                        ),
                    );
                    (events, None, false)
                }
            } else {
                state.hands[player_idx].push(card);
                let distinct = count_distinct_numbers(&state.hands[player_idx]);
                if distinct >= FLIP7_TARGET_COUNT {
                    state.statuses[player_idx] = PlayerRoundStatus::FlipSeven;
                    state.flip7_player_idx = Some(player_idx);
                    events.push(GameEvent::public(
                        format!(
                            "{name} flipped {n} for FLIP 7! (+{} bonus!)",
                            state.rules.flip7_bonus
                        ),
                        SfxCue::FlipSeven,
                    ));
                    (events, None, true)
                } else {
                    events.push(
                        GameEvent::public(
                            format!("{name} flipped {n} ({distinct}/7)."),
                            SfxCue::CardFlip,
                        )
                        .with_animation(
                            platform_core::SceneAnimationHint::MoveCard {
                                from: platform_core::SceneZone::Deck,
                                to: platform_core::SceneZone::Hand {
                                    player_id: state.players[player_idx].id.clone(),
                                    slot: state.hands[player_idx].len().saturating_sub(1),
                                },
                                card_key: card.card_key(),
                                face_up: true,
                                count: 1,
                            },
                        ),
                    );
                    (events, None, false)
                }
            }
        }
        Flip7Card::Modifier(m) => {
            state.hands[player_idx].push(card);
            events.push(
                GameEvent::public(
                    format!("{name} flipped modifier {}!", m.label()),
                    SfxCue::CardFlip,
                )
                .with_animation(platform_core::SceneAnimationHint::MoveCard {
                    from: platform_core::SceneZone::Deck,
                    to: platform_core::SceneZone::Hand {
                        player_id: state.players[player_idx].id.clone(),
                        slot: state.hands[player_idx].len().saturating_sub(1),
                    },
                    card_key: card.card_key(),
                    face_up: true,
                    count: 1,
                }),
            );
            (events, None, false)
        }
        Flip7Card::Action(ActionKind::SecondChance) => {
            if !has_second_chance(&state.hands[player_idx]) {
                state.hands[player_idx].push(card);
                events.push(GameEvent::public(
                    format!("{name} gained a Second Chance!"),
                    SfxCue::AbilityTrigger,
                ));
                (events, None, false)
            } else {
                let note = if in_flip_three {
                    "set aside to pass after Flip Three"
                } else {
                    "must pass it to another player"
                };
                events.push(GameEvent::public(
                    format!("{name} flipped an extra Second Chance ({note})."),
                    SfxCue::AbilityTrigger,
                ));
                (events, Some(card), false)
            }
        }
        Flip7Card::Action(action) => {
            let note = if in_flip_three {
                "set aside until Flip Three finishes"
            } else {
                "choose a target"
            };
            events.push(GameEvent::public(
                format!("{name} flipped {} ({note})!", action.label()),
                SfxCue::AbilityTrigger,
            ));
            (events, Some(card), false)
        }
    }
}

fn resolve_assigned_action(
    state: &mut Flip7State,
    pending: PendingActionState,
    target_idx: usize,
) -> Vec<GameEvent> {
    let source_name = state.players[pending.source_idx].name.clone();
    let target_name = state.players[target_idx].name.clone();
    let mut events = Vec::new();

    match pending.action {
        ActionKind::Freeze => {
            state.discard.push(pending.card);
            state.statuses[target_idx] = PlayerRoundStatus::Stayed;
            state.frozen[target_idx] = true;
            let score =
                calculate_hand_score(&state.hands[target_idx], false, state.rules.flip7_bonus)
                    .total;
            if pending.source_idx == target_idx {
                events.push(GameEvent::public(
                    format!("{source_name} used FREEZE on themselves and banked {score} pts!"),
                    SfxCue::AbilityTrigger,
                ));
            } else {
                events.push(GameEvent::public(
                    format!("{source_name} FROZE {target_name}! They bank {score} pts."),
                    SfxCue::AbilityTrigger,
                ));
            }
        }
        ActionKind::SecondChance => {
            state.hands[target_idx].push(pending.card);
            events.push(GameEvent::public(
                format!("{source_name} gave Second Chance to {target_name}!"),
                SfxCue::AbilityTrigger,
            ));
        }
        ActionKind::FlipThree => {
            state.discard.push(pending.card);
            if pending.source_idx == target_idx {
                events.push(GameEvent::public(
                    format!("{source_name} used FLIP 3 on themselves!"),
                    SfxCue::AbilityTrigger,
                ));
            } else {
                events.push(GameEvent::public(
                    format!("{source_name} hit {target_name} with FLIP 3!"),
                    SfxCue::AbilityTrigger,
                ));
            }

            let mut deferred = Vec::new();
            for flip_num in 1..=3 {
                if state.statuses[target_idx] != PlayerRoundStatus::Active {
                    break;
                }
                let Some((card, reshuffle)) = draw_card(state) else {
                    if !deferred.is_empty() {
                        state.discard.append(&mut deferred);
                    }
                    events.extend(end_round(state, None));
                    return events;
                };
                if let Some(ev) = reshuffle {
                    events.push(ev);
                }

                let (mut card_events, deferred_action, flip7_hit) =
                    apply_drawn_card(state, target_idx, card, true);
                events.append(&mut card_events);

                if let Some(act_card) = deferred_action {
                    deferred.push(act_card);
                }

                if flip7_hit {
                    if !deferred.is_empty() {
                        state.discard.append(&mut deferred);
                    }
                    events.extend(end_round(state, Some(target_idx)));
                    return events;
                }

                if state.statuses[target_idx] == PlayerRoundStatus::Busted {
                    if !deferred.is_empty() {
                        let dropped = deferred.len();
                        state.discard.append(&mut deferred);
                        events.push(GameEvent::public(
                            format!(
                                "{target_name} busted during FLIP 3 (flip {flip_num}/3); {dropped} queued action card(s) discarded."
                            ),
                            SfxCue::Bust,
                        ));
                    }
                    break;
                }
            }

            if !deferred.is_empty() {
                push_deferred_front(&mut state.pending_queue, target_idx, deferred);
            }
        }
    }

    events
}

fn drive_queue(state: &mut Flip7State) -> Vec<GameEvent> {
    let mut events = Vec::new();
    while state.phase == Flip7Phase::Playing && state.pending_action.is_none() {
        if all_players_exited(state) {
            events.extend(end_round(state, None));
            return events;
        }

        let Some(step) = state.pending_queue.pop_front() else {
            // Initial deal finished cleanly; place turn on first active player from start_player_idx.
            let count = state.players.len();
            if let Some(first_active) = (0..count)
                .map(|off| (state.start_player_idx + off) % count)
                .find(|&idx| state.statuses[idx] == PlayerRoundStatus::Active)
            {
                state.active_player_idx = first_active;
            }
            return events;
        };

        match step {
            QueuedStep::InitialDealCard { player_idx } => {
                if state.statuses[player_idx] != PlayerRoundStatus::Active {
                    continue;
                }
                let Some((card, reshuffle)) = draw_card(state) else {
                    events.extend(end_round(state, None));
                    return events;
                };
                if let Some(ev) = reshuffle {
                    events.push(ev);
                }
                let (mut card_events, deferred_action, flip7_hit) =
                    apply_drawn_card(state, player_idx, card, false);
                events.append(&mut card_events);
                if flip7_hit {
                    if let Some(act_card) = deferred_action {
                        state.discard.push(act_card);
                    }
                    events.extend(end_round(state, Some(player_idx)));
                    return events;
                }
                if let Some(act_card) = deferred_action {
                    state
                        .pending_queue
                        .push_front(QueuedStep::ChooseActionTarget {
                            source_idx: player_idx,
                            card: act_card,
                        });
                }
            }
            QueuedStep::ChooseActionTarget { source_idx, card } => {
                let Flip7Card::Action(action) = card else {
                    state.discard.push(card);
                    continue;
                };

                // Only an active player resolves a queued target choice.
                if state.statuses[source_idx] != PlayerRoundStatus::Active {
                    state.discard.push(card);
                    let name = &state.players[source_idx].name;
                    events.push(GameEvent::public(
                        format!("{name} is out of the round — {} discarded.", action.label()),
                        SfxCue::ButtonTap,
                    ));
                    continue;
                }

                // If a deferred Second Chance pops after the player spent their first one, they keep it.
                if action == ActionKind::SecondChance
                    && !has_second_chance(&state.hands[source_idx])
                {
                    state.hands[source_idx].push(card);
                    let name = &state.players[source_idx].name;
                    events.push(GameEvent::public(
                        format!("{name} kept the extra Second Chance!"),
                        SfxCue::AbilityTrigger,
                    ));
                    continue;
                }

                let valid_target_indices = valid_targets_for(state, source_idx, action);
                if valid_target_indices.is_empty() {
                    state.discard.push(card);
                    events.push(GameEvent::public(
                        format!("No valid target for {} — card discarded.", action.label()),
                        SfxCue::ButtonTap,
                    ));
                    continue;
                }

                state.active_player_idx = source_idx;
                state.pending_action = Some(PendingActionState {
                    source_idx,
                    card,
                    action,
                    valid_target_indices,
                });
                return events;
            }
            QueuedStep::AdvanceTurnAfter { turn_owner_idx } => {
                let count = state.players.len();
                if let Some(next_idx) = (1..=count)
                    .map(|off| (turn_owner_idx + off) % count)
                    .find(|&idx| state.statuses[idx] == PlayerRoundStatus::Active)
                {
                    state.active_player_idx = next_idx;
                } else {
                    events.extend(end_round(state, None));
                }
                return events;
            }
        }
    }
    events
}

fn sweep_pending_to_discard(state: &mut Flip7State) {
    if let Some(pending) = state.pending_action.take() {
        state.discard.push(pending.card);
    }
    while let Some(step) = state.pending_queue.pop_front() {
        if let QueuedStep::ChooseActionTarget { card, .. } = step {
            state.discard.push(card);
        }
    }
}

fn end_round(state: &mut Flip7State, flip7_idx: Option<usize>) -> Vec<GameEvent> {
    sweep_pending_to_discard(state);

    // Freeze remaining active players in place for display when someone hits Flip 7.
    if flip7_idx.is_some() {
        for status in &mut state.statuses {
            if *status == PlayerRoundStatus::Active {
                *status = PlayerRoundStatus::Stayed;
            }
        }
    }

    let count = state.players.len();
    let mut round_scores = Vec::with_capacity(count);
    let mut breakdowns = Vec::with_capacity(count);
    for idx in 0..count {
        let busted = state.statuses[idx] == PlayerRoundStatus::Busted;
        let breakdown = calculate_hand_score(&state.hands[idx], busted, state.rules.flip7_bonus);
        round_scores.push(breakdown.total);
        breakdowns.push(breakdown);
    }

    let best_round_score = round_scores.iter().copied().max().unwrap_or(0);
    let mut player_results = Vec::with_capacity(count);
    for (idx, player) in state.players.iter().enumerate() {
        let b = breakdowns[idx];
        state.last_round_scores[idx] = b.total;
        let new_total = state.total_scores[idx].saturating_add(b.total);
        state.total_scores[idx] = new_total;

        player_results.push(PlayerRoundResult {
            player_id: player.id.clone(),
            name: player.name.clone(),
            status: state.statuses[idx],
            frozen: state.frozen[idx],
            cards: state.hands[idx]
                .iter()
                .copied()
                .map(CardView::from_card)
                .collect(),
            number_sum: b.number_sum,
            has_x2: b.has_x2,
            plus_modifier_sum: b.plus_modifier_sum,
            flip7_bonus: b.flip7_bonus,
            round_score: b.total,
            new_total,
            is_winner: best_round_score > 0 && b.total == best_round_score,
        });
    }

    state.last_round_summary = Some(RoundSummary {
        round_number: state.round_number,
        flip7_player_id: flip7_idx.map(|i| state.players[i].id.clone()),
        player_results,
    });

    let game_over = match state.rules.end_mode {
        Flip7EndMode::ScoreLimit => state
            .total_scores
            .iter()
            .any(|&score| score >= state.rules.target_score),
        Flip7EndMode::FixedRounds => state.round_number >= u16::from(state.rules.fixed_rounds),
    };

    if game_over {
        state.phase = Flip7Phase::GameOver;
        state.winner_ids = compute_match_winners(state);
        let winner_names: Vec<&str> = state
            .players
            .iter()
            .filter(|p| state.winner_ids.contains(&p.id))
            .map(|p| p.name.as_str())
            .collect();
        vec![GameEvent::public(
            format!("Match over! Winner: {}.", winner_names.join(" & ")),
            SfxCue::Victory,
        )]
    } else {
        state.phase = Flip7Phase::RoundEnd;
        let reason = if let Some(idx) = flip7_idx {
            format!("{} ended the round with FLIP 7!", state.players[idx].name)
        } else {
            "All players finished the round!".to_owned()
        };
        vec![GameEvent::public(
            format!("{reason} Round {} scores are in.", state.round_number),
            SfxCue::RoundEnd,
        )]
    }
}

fn compute_match_winners(state: &Flip7State) -> Vec<PlayerId> {
    let max_total = state.total_scores.iter().copied().max().unwrap_or(0);
    let max_last_round = state
        .players
        .iter()
        .enumerate()
        .filter(|(i, _)| state.total_scores[*i] == max_total)
        .map(|(i, _)| state.last_round_scores[i])
        .max()
        .unwrap_or(0);

    state
        .players
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            state.total_scores[*i] == max_total && state.last_round_scores[*i] == max_last_round
        })
        .map(|(_, p)| p.id.clone())
        .collect()
}

fn build_pending_action_view(state: &Flip7State) -> Option<PendingActionView> {
    let pending = state.pending_action.as_ref()?;
    Some(PendingActionView {
        source_player_id: state.players[pending.source_idx].id.clone(),
        action: pending.action,
        card: CardView::from_card(pending.card),
        valid_target_ids: pending
            .valid_target_indices
            .iter()
            .map(|&idx| state.players[idx].id.clone())
            .collect(),
    })
}

fn build_seat_views(state: &Flip7State) -> Vec<Flip7SeatView> {
    state
        .players
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            let status = state.statuses[idx];
            let busted = status == PlayerRoundStatus::Busted;
            let breakdown =
                calculate_hand_score(&state.hands[idx], busted, state.rules.flip7_bonus);
            Flip7SeatView {
                id: p.id.clone(),
                name: p.name.clone(),
                avatar: p.avatar,
                is_bot: p.is_bot,
                status,
                frozen: state.frozen[idx],
                cards: state.hands[idx]
                    .iter()
                    .copied()
                    .map(CardView::from_card)
                    .collect(),
                number_count: breakdown.distinct_numbers as u8,
                has_x2: breakdown.has_x2,
                has_second_chance: has_second_chance(&state.hands[idx]),
                live_round_score: breakdown.total,
                total_score: state.total_scores[idx],
                last_round_score: state.last_round_scores[idx],
            }
        })
        .collect()
}

fn count_queued_actions(queue: &VecDeque<QueuedStep>) -> usize {
    queue
        .iter()
        .filter(|step| matches!(step, QueuedStep::ChooseActionTarget { .. }))
        .count()
}

fn flip7_scene_card(card: Flip7Card, owner_id: Option<PlayerId>) -> SceneCard {
    SceneCard::face_up(
        card.card_key(),
        card.label(),
        card.sublabel().map(str::to_owned),
        card.accent_hex(),
        owner_id,
    )
}
