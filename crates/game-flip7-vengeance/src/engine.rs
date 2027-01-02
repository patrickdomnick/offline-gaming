use crate::bot::bot_decide;
use crate::rules::{GAME_ID, VengeanceEndMode, VengeanceRules, built_in_presets, rule_schema};
use crate::types::{
    CardTargetOption, PendingPrompt, PendingPromptKind, PlayerRoundResult, PlayerRoundStatus,
    PlayerTableView, RoundSummary, VengeanceAction, VengeanceCard, VengeancePhase,
    VengeancePlayerView, VengeanceTvView,
};
use platform_core::{
    CardKeySpec, GameActionError, GameDescriptor, GameEvent, GameModule, PlayerId, PlayerInfo,
    RuleValue, SceneCard, SceneSeat, SceneStanding, SeatCardLayout, SfxCue, TableSceneSpec,
};
use rand::SeedableRng;
use rand::seq::SliceRandom;
use rand_chacha::ChaCha8Rng;
use std::collections::{BTreeMap, BTreeSet};

/// Minimum and maximum seats supported by Flip 7: With a Vengeance.
pub const MIN_PLAYERS: usize = 2;
pub const MAX_PLAYERS: usize = 8;

/// Internal queued or interactive task awaiting execution or player input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingTask {
    InitialDeal {
        player_idx: usize,
    },
    ForcedDraw {
        target_idx: usize,
        remaining: u8,
    },
    AssignModifier {
        actor_idx: usize,
        card: VengeanceCard,
    },
    AssignActionTarget {
        actor_idx: usize,
        card: VengeanceCard,
    },
    ResolveSwap {
        actor_idx: usize,
        card: VengeanceCard,
    },
    ResolveSteal {
        actor_idx: usize,
        card: VengeanceCard,
    },
    ResolveDiscard {
        actor_idx: usize,
        card: VengeanceCard,
    },
    ResolveFlip7Bonus {
        winner_idx: usize,
    },
}

impl PendingTask {
    fn held_card(&self) -> Option<VengeanceCard> {
        match self {
            Self::AssignModifier { card, .. }
            | Self::AssignActionTarget { card, .. }
            | Self::ResolveSwap { card, .. }
            | Self::ResolveSteal { card, .. }
            | Self::ResolveDiscard { card, .. } => Some(*card),
            _ => None,
        }
    }
}

/// Breakdown of a single player's round score calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineScoreBreakdown {
    pub number_sum: i32,
    pub had_div2: bool,
    pub minus_total: i32,
    pub flip7_bonus_delta: i32,
    pub zero_locked: bool,
    pub round_delta: i32,
}

/// Complete authoritative state for a Flip 7: With a Vengeance match.
#[derive(Debug, Clone)]
pub struct VengeanceState {
    pub rules: VengeanceRules,
    pub players: Vec<PlayerInfo>,
    pub phase: VengeancePhase,
    pub round_number: u16,
    pub round_starter_idx: usize,
    pub active_player_idx: usize,
    pub turn_owner_idx: usize,
    pub needs_initial_starter: bool,
    pub advance_turn_when_idle: bool,
    pub rng_seed: u64,
    pub shuffle_counter: u64,
    pub deck: Vec<VengeanceCard>,
    pub discard: Vec<VengeanceCard>,
    pub lines: Vec<Vec<VengeanceCard>>,
    pub statuses: Vec<PlayerRoundStatus>,
    pub total_scores: Vec<i32>,
    pub last_round_deltas: Vec<i32>,
    pub pending_stack: Vec<PendingTask>,
    pub flip7_player_idx: Option<usize>,
    pub flip7_subtract_target_idx: Option<usize>,
    pub last_banner: Option<(String, String)>,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}

/// Builds the official standalone 108-card *Flip 7: With a Vengeance* deck:
/// - Standard numbers (89): `1`×1 .. `6`×6, `7`×6, `8`×8 .. `12`×12, `13`×12
/// - Special numbers (3): `special_zero`, `unlucky_7`, `lucky_13`
/// - Negative modifiers (6): `-2`, `-4`, `-6`, `-8`, `-10`, `÷2`
/// - Take-that actions (10): 2 each of `just_one_more`, `flip_four`, `swap`, `steal`, `discard`
pub fn build_standard_deck() -> Vec<VengeanceCard> {
    let mut deck = Vec::with_capacity(108);

    for value in 1..=13u8 {
        let copies = match value {
            7 => 6,
            13 => 12,
            n => n as usize,
        };
        for _ in 0..copies {
            deck.push(VengeanceCard::Number { value });
        }
    }

    deck.push(VengeanceCard::SpecialZero);
    deck.push(VengeanceCard::Unlucky7);
    deck.push(VengeanceCard::Lucky13);

    for value in [2u8, 4, 6, 8, 10] {
        deck.push(VengeanceCard::Minus { value });
    }
    deck.push(VengeanceCard::Div2);

    for _ in 0..2 {
        deck.push(VengeanceCard::JustOneMore);
        deck.push(VengeanceCard::FlipFour);
        deck.push(VengeanceCard::Swap);
        deck.push(VengeanceCard::Steal);
        deck.push(VengeanceCard::Discard);
    }

    debug_assert_eq!(deck.len(), 108);
    deck
}

/// Unit plugin implementing [`GameModule`] for Flip 7: With a Vengeance.
#[derive(Debug, Default, Clone, Copy)]
pub struct Flip7VengeanceGame;

impl GameModule for Flip7VengeanceGame {
    type State = VengeanceState;
    type Action = VengeanceAction;
    type PlayerView = VengeancePlayerView;
    type TvView = VengeanceTvView;

    fn descriptor(&self) -> GameDescriptor {
        let mut card_keys = vec![CardKeySpec::new("back", "Card Back", "Back")];
        for v in 1..=13u8 {
            card_keys.push(CardKeySpec::new(
                format!("num_{v}"),
                format!("{v}"),
                "Number",
            ));
        }
        card_keys.push(CardKeySpec::new("special_zero", "0 (The Zero)", "Special"));
        card_keys.push(CardKeySpec::new("unlucky_7", "Unlucky 7", "Special"));
        card_keys.push(CardKeySpec::new("lucky_13", "Lucky 13", "Special"));
        for v in [2u8, 4, 6, 8, 10] {
            card_keys.push(CardKeySpec::new(
                format!("mod_minus{v}"),
                format!("-{v}"),
                "Modifier",
            ));
        }
        card_keys.push(CardKeySpec::new("mod_div2", "÷2", "Modifier"));
        card_keys.push(CardKeySpec::new(
            "act_just_one_more",
            "Just One More",
            "Action",
        ));
        card_keys.push(CardKeySpec::new("act_flip_four", "Flip Four", "Action"));
        card_keys.push(CardKeySpec::new("act_swap", "Swap", "Action"));
        card_keys.push(CardKeySpec::new("act_steal", "Steal", "Action"));
        card_keys.push(CardKeySpec::new("act_discard", "Discard", "Action"));
        debug_assert_eq!(card_keys.len(), 28);

        GameDescriptor {
            id: GAME_ID.into(),
            name: "Flip 7: With a Vengeance".into(),
            tagline: "Totally Evil push-your-luck with Zero Lock, negative modifiers, and vicious sabotage.".into(),
            min_players: MIN_PLAYERS,
            max_players: MAX_PLAYERS,
            rule_schema: rule_schema(),
            default_rules: VengeanceRules::default().to_map(),
            built_in_presets: built_in_presets(),
            card_keys,
        }
    }

    fn validate_rules(&self, rules: &BTreeMap<String, RuleValue>) -> Result<(), String> {
        VengeanceRules::from_map(rules).map(|_| ())
    }

    fn new_match(
        &self,
        players: &[PlayerInfo],
        rules: &BTreeMap<String, RuleValue>,
        seed: u64,
    ) -> Result<Self::State, String> {
        if players.len() < MIN_PLAYERS || players.len() > MAX_PLAYERS {
            return Err(format!(
                "Flip 7: With a Vengeance requires {MIN_PLAYERS}..={MAX_PLAYERS} players, got {}",
                players.len()
            ));
        }
        let parsed_rules = VengeanceRules::from_map(rules)?;
        let count = players.len();
        let mut deck = build_standard_deck();
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        deck.shuffle(&mut rng);

        let mut state = VengeanceState {
            rules: parsed_rules,
            players: players.to_vec(),
            phase: VengeancePhase::Playing,
            round_number: 1,
            round_starter_idx: 0,
            active_player_idx: 0,
            turn_owner_idx: 0,
            needs_initial_starter: true,
            advance_turn_when_idle: false,
            rng_seed: seed,
            shuffle_counter: 1,
            deck,
            discard: Vec::new(),
            lines: vec![Vec::new(); count],
            statuses: vec![PlayerRoundStatus::Active; count],
            total_scores: vec![0; count],
            last_round_deltas: vec![0; count],
            pending_stack: Vec::new(),
            flip7_player_idx: None,
            flip7_subtract_target_idx: None,
            last_banner: None,
            last_round_summary: None,
            winner_ids: Vec::new(),
        };

        enqueue_initial_deal(&mut state);
        let mut _events = Vec::new();
        drain_pending_tasks(&mut state, &mut _events);
        Ok(state)
    }

    fn apply_action(
        &self,
        state: &mut Self::State,
        player_id: &PlayerId,
        action: Self::Action,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        if state.phase == VengeancePhase::RoundEnd {
            return Err(GameActionError::InvalidPhase(
                "round has ended; start the next round".into(),
            ));
        }
        if state.phase == VengeancePhase::GameOver {
            return Err(GameActionError::InvalidPhase(
                "match is already over".into(),
            ));
        }

        let actor_idx = player_index(state, player_id)
            .ok_or_else(|| GameActionError::InvalidTarget("unknown player seat".into()))?;

        let mut events = Vec::new();

        if let Some(top_task) = state.pending_stack.last().cloned() {
            apply_pending_action(state, actor_idx, top_task, action, &mut events)?;
            drain_pending_tasks(state, &mut events);
            return Ok(events);
        }

        if actor_idx != state.active_player_idx {
            return Err(GameActionError::NotYourTurn);
        }
        if state.statuses[actor_idx] != PlayerRoundStatus::Active {
            return Err(GameActionError::InvalidPhase(
                "player is no longer active this round".into(),
            ));
        }

        match action {
            VengeanceAction::Hit => {
                let name = state.players[actor_idx].name.clone();
                let Some(card) = draw_card(state, &mut events) else {
                    events.push(GameEvent::public(
                        "Deck exhausted — ending round immediately.".to_owned(),
                        SfxCue::RoundEnd,
                    ));
                    events.extend(end_round(state, true));
                    return Ok(events);
                };
                events.push(GameEvent::public(
                    format!("{name} flips {}!", card.label()),
                    SfxCue::CardFlip,
                ));
                state.turn_owner_idx = actor_idx;
                state.advance_turn_when_idle = true;
                resolve_drawn_card(state, actor_idx, card, &mut events);
                drain_pending_tasks(state, &mut events);
                Ok(events)
            }
            VengeanceAction::Stay => {
                if holds_special_zero(&state.lines[actor_idx]) {
                    return Err(GameActionError::RuleViolation(
                        "holding The Zero forces you to keep hitting until Flip 7, Unlucky 7, or bust".into(),
                    ));
                }
                state.statuses[actor_idx] = PlayerRoundStatus::Stayed;
                let score = compute_line_score(
                    &state.lines[actor_idx],
                    PlayerRoundStatus::Stayed,
                    &state.rules,
                    0,
                )
                .round_delta;
                let name = state.players[actor_idx].name.clone();
                events.push(GameEvent::public(
                    format!("{name} stays with {score} pts!"),
                    SfxCue::ButtonTap,
                ));
                set_banner(state, format!("{name} stayed ({score} pts)"), "#38d9a9");
                state.turn_owner_idx = actor_idx;
                state.advance_turn_when_idle = true;
                drain_pending_tasks(state, &mut events);
                Ok(events)
            }
            _ => Err(GameActionError::InvalidPhase(
                "only hit or stay are allowed when no evil choice is pending".into(),
            )),
        }
    }

    fn start_next_round(
        &self,
        state: &mut Self::State,
        seed: u64,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        if state.phase != VengeancePhase::RoundEnd {
            return Err(GameActionError::InvalidPhase(
                "can only start next round from round_end phase".into(),
            ));
        }

        let count = state.players.len();
        // Gather all round cards back into the deck and shuffle cleanly with the new seed.
        let mut deck = build_standard_deck();
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        deck.shuffle(&mut rng);

        state.round_number = state.round_number.saturating_add(1);
        state.round_starter_idx = (state.round_starter_idx + 1) % count;
        state.active_player_idx = state.round_starter_idx;
        state.turn_owner_idx = state.round_starter_idx;
        state.needs_initial_starter = true;
        state.advance_turn_when_idle = false;
        state.rng_seed = seed;
        state.shuffle_counter = 1;
        state.deck = deck;
        state.discard.clear();
        state.lines = vec![Vec::new(); count];
        state.statuses = vec![PlayerRoundStatus::Active; count];
        state.pending_stack.clear();
        state.flip7_player_idx = None;
        state.flip7_subtract_target_idx = None;
        state.last_banner = None;
        state.phase = VengeancePhase::Playing;

        let mut events = vec![GameEvent::public(
            format!(
                "Round {} begins! Dealing opening cards...",
                state.round_number
            ),
            SfxCue::CardDeal,
        )];
        enqueue_initial_deal(state);
        drain_pending_tasks(state, &mut events);
        Ok(events)
    }

    fn project_for_player(
        &self,
        state: &Self::State,
        viewer: Option<&PlayerId>,
    ) -> Self::PlayerView {
        let prompt = build_pending_prompt(state);
        let (forced_draw_target_id, forced_draw_remaining) = current_forced_draw(state);
        let active_player_id = state.players[state.active_player_idx].id.clone();

        let (can_hit, can_stay) = if state.phase == VengeancePhase::Playing && prompt.is_none() {
            if let Some(v) = viewer
                && let Some(idx) = player_index(state, v)
                && idx == state.active_player_idx
                && state.statuses[idx] == PlayerRoundStatus::Active
            {
                let must_hit = holds_special_zero(&state.lines[idx]);
                (true, !must_hit)
            } else {
                (false, false)
            }
        } else {
            (false, false)
        };

        VengeancePlayerView {
            phase: state.phase,
            round_number: state.round_number,
            rules: state.rules.clone(),
            deck_count: state.deck.len(),
            discard_count: state.discard.len(),
            discard_top: state.discard.last().copied().map(VengeanceCard::to_view),
            active_player_id,
            pending_prompt: prompt,
            forced_draw_target_id,
            forced_draw_remaining,
            players: build_player_table_views(state),
            viewer_id: viewer.cloned(),
            can_hit,
            can_stay,
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_for_tv(&self, state: &Self::State) -> Self::TvView {
        let prompt = build_pending_prompt(state);
        let (forced_draw_target_id, forced_draw_remaining) = current_forced_draw(state);

        VengeanceTvView {
            phase: state.phase,
            round_number: state.round_number,
            rules: state.rules.clone(),
            deck_count: state.deck.len(),
            discard_count: state.discard.len(),
            discard_top: state.discard.last().copied().map(VengeanceCard::to_view),
            active_player_id: state.players[state.active_player_idx].id.clone(),
            pending_prompt: prompt,
            forced_draw_target_id,
            forced_draw_remaining,
            players: build_player_table_views(state),
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_table_scene(&self, state: &Self::State) -> TableSceneSpec {
        let prompt = build_pending_prompt(state);
        let phase_label = match state.phase {
            VengeancePhase::Playing => match prompt.as_ref().map(|p| p.kind) {
                Some(PendingPromptKind::AssignModifier) => "ASSIGN PENALTY".to_owned(),
                Some(PendingPromptKind::AssignActionTarget) => "CHOOSE TARGET".to_owned(),
                Some(PendingPromptKind::SwapCards) => "SWAP CARDS".to_owned(),
                Some(PendingPromptKind::StealCard) => "STEAL CARD".to_owned(),
                Some(PendingPromptKind::DiscardCard) => "DISCARD CARD".to_owned(),
                Some(PendingPromptKind::Flip7Bonus) => "BRUTAL FLIP 7!".to_owned(),
                None => "HIT OR STAY".to_owned(),
            },
            VengeancePhase::RoundEnd => "ROUND END".to_owned(),
            VengeancePhase::GameOver => "GAME OVER".to_owned(),
        };

        let (banner_text, banner_accent_hex) = if let Some(ref p) = prompt {
            (Some(p.description.clone()), Some("#ff4d6d".to_owned()))
        } else if let Some((ref text, ref accent)) = state.last_banner {
            (Some(text.clone()), Some(accent.clone()))
        } else {
            (None, None)
        };

        let center_cards = match prompt.as_ref() {
            Some(p) => {
                if let Some(ref card_view) = p.card {
                    vec![SceneCard::face_up(
                        card_view.card_key.clone(),
                        card_view.label.clone(),
                        card_view.sublabel.clone(),
                        card_view.accent_hex.clone(),
                        Some(p.actor_id.clone()),
                    )]
                } else if p.kind == PendingPromptKind::Flip7Bonus {
                    vec![SceneCard::face_up(
                        "lucky_13",
                        "FLIP 7!".to_owned(),
                        Some(format!("±{}", state.rules.flip7_bonus)),
                        "#ff4d6d",
                        Some(p.actor_id.clone()),
                    )]
                } else {
                    Vec::new()
                }
            }
            None => Vec::new(),
        };

        let seats: Vec<platform_core::SceneSeat> = state
            .players
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let is_active =
                    state.phase == VengeancePhase::Playing && idx == state.active_player_idx;
                let is_highlighted = state.statuses[idx] == PlayerRoundStatus::Flip7
                    || prompt
                        .as_ref()
                        .is_some_and(|pr| pr.valid_players.contains(&p.id));
                let cards = state.lines[idx]
                    .iter()
                    .map(|c| {
                        SceneCard::face_up(
                            c.card_key(),
                            c.label(),
                            c.sublabel(),
                            c.accent_hex(),
                            Some(p.id.clone()),
                        )
                    })
                    .collect();

                let projected = projected_round_score(state, idx);
                let score_label = if state.phase == VengeancePhase::Playing {
                    format!("{} ({projected:+})", state.total_scores[idx])
                } else {
                    format!("{} pts", state.total_scores[idx])
                };

                SceneSeat {
                    player_id: p.id.clone(),
                    name: p.name.clone(),
                    avatar: p.avatar,
                    is_bot: p.is_bot,
                    connected: p.connected,
                    is_active,
                    is_highlighted,
                    status_badge: seat_badge(&state.lines[idx], state.statuses[idx]),
                    score_label,
                    layout: SeatCardLayout::Row,
                    cards,
                }
            })
            .collect();

        let mut standings: Vec<SceneStanding> = if let Some(ref summary) = state.last_round_summary
            && state.phase != VengeancePhase::Playing
        {
            summary
                .player_results
                .iter()
                .map(|r| {
                    let badge = if summary.flip7_player_id.as_ref() == Some(&r.player_id) {
                        "FLIP 7!".to_owned()
                    } else if r.status == PlayerRoundStatus::Busted {
                        "BUSTED".to_owned()
                    } else if r.zero_locked {
                        "ZERO LOCK".to_owned()
                    } else if r.flip7_bonus_delta < 0 {
                        format!("{} BRUTAL", r.flip7_bonus_delta)
                    } else {
                        String::new()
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
                        delta_label: format!("{:+}", r.round_delta),
                        badge,
                        is_winner: state.winner_ids.contains(&r.player_id) || r.is_round_winner,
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
                        format!("{:+}", state.last_round_deltas[idx])
                    } else {
                        String::new()
                    },
                    badge: seat_badge(&state.lines[idx], state.statuses[idx]).unwrap_or_default(),
                    is_winner: state.winner_ids.contains(&p.id),
                })
                .collect()
        };
        // Highest score wins in Flip 7: With a Vengeance.
        standings.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.name.cmp(&b.name)));

        let rule_summary = match state.rules.end_mode {
            VengeanceEndMode::ScoreLimit => format!(
                "Score Limit: {} | Flip 7: +{} | Brutal Mode: {}",
                state.rules.target_score,
                state.rules.flip7_bonus,
                if state.rules.brutal_mode { "ON" } else { "OFF" }
            ),
            VengeanceEndMode::FixedRounds => format!(
                "Fixed Rounds: {} | Flip 7: +{} | Brutal Mode: {}",
                state.rules.fixed_rounds,
                state.rules.flip7_bonus,
                if state.rules.brutal_mode { "ON" } else { "OFF" }
            ),
        };

        let discard_top = state.discard.last().copied().map(|c| {
            SceneCard::face_up(c.card_key(), c.label(), c.sublabel(), c.accent_hex(), None)
        });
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

        let show_podium = matches!(
            state.phase,
            VengeancePhase::RoundEnd | VengeancePhase::GameOver
        );
        let (_, forced_rem) = current_forced_draw(state);
        let stage_mode = if show_podium {
            platform_core::StageMode::RoundPodium
        } else if prompt.is_some() {
            platform_core::StageMode::DuelFocus
        } else {
            platform_core::StageMode::EscalationLane
        };
        let tension_level = (28u8
            .saturating_add(if state.rules.brutal_mode { 20 } else { 0 })
            .saturating_add(if forced_rem > 0 { 30 } else { 0 })
            .saturating_add(if prompt.is_some() { 18 } else { 0 }))
        .min(100);
        let prompt_detail = if forced_rem > 0 {
            Some(format!("FORCED DRAWS LEFT: {forced_rem}"))
        } else {
            None
        };
        TableSceneSpec {
            game_id: GAME_ID.to_owned(),
            game_title: "Flip 7 Vengeance".to_owned(),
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
            can_next_round: state.phase == VengeancePhase::RoundEnd,
            match_over: state.phase == VengeancePhase::GameOver,
            rule_summary,
            current_player_id: current_player_id.clone(),
            next_player_id,
            turn_direction: platform_core::TurnDirection::Clockwise,
            stage_mode,
            tension_level,
            focus_player_id: current_player_id,
            prompt_detail,
            show_direction_ring: false,
            ..TableSceneSpec::default()
        }
    }

    fn is_match_over(&self, state: &Self::State) -> bool {
        state.phase == VengeancePhase::GameOver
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum NumberKey {
    SpecialZero,
    Regular(u8),
    Lucky13,
}

pub(crate) fn number_key(card: VengeanceCard) -> Option<NumberKey> {
    match card {
        VengeanceCard::Number { value } => Some(NumberKey::Regular(value)),
        VengeanceCard::SpecialZero => Some(NumberKey::SpecialZero),
        VengeanceCard::Unlucky7 => Some(NumberKey::Regular(7)),
        VengeanceCard::Lucky13 => Some(NumberKey::Lucky13),
        _ => None,
    }
}

/// Counts unique number identities in a player's line (`Lucky 13` is distinct from `13`,
/// `Special Zero` is distinct, `Unlucky 7` shares the `7` slot with regular `7`).
pub fn unique_number_count(line: &[VengeanceCard]) -> usize {
    let mut keys = BTreeSet::new();
    for &card in line {
        if let Some(key) = number_key(card) {
            keys.insert(key);
        }
    }
    keys.len()
}

pub(crate) fn line_contains_key(line: &[VengeanceCard], target: NumberKey) -> bool {
    line.iter().any(|&c| number_key(c) == Some(target))
}

/// Returns `true` if the line currently contains The Zero (`special_zero`).
pub fn holds_special_zero(line: &[VengeanceCard]) -> bool {
    line.contains(&VengeanceCard::SpecialZero)
}

/// Returns `true` if the line currently contains Unlucky 7 (`unlucky_7`).
pub fn holds_unlucky_7(line: &[VengeanceCard]) -> bool {
    line.contains(&VengeanceCard::Unlucky7)
}

/// Returns `true` if the line currently contains Lucky 13 (`lucky_13`).
pub fn holds_lucky_13(line: &[VengeanceCard]) -> bool {
    line.contains(&VengeanceCard::Lucky13)
}

/// Computes the exact round score breakdown for a player's line using the rules scoring order:
/// 1. Unless Flip 7 achieved, busted players and `special_zero` holders have a `0` base score
///    (in Brutal Mode, negative modifiers are still subtracted; in normal mode, busted/zeroed
///    scores stay `0` unless affected by external delta).
/// 2. Otherwise: `sum(numbers)` -> if `div2` present integer-divide by 2 -> subtract minus modifiers
///    -> apply `flip7_bonus_delta` (`+flip7_bonus` for Flip 7 self-bonus, or `-flip7_bonus` when
///    targeted in Brutal Mode).
pub fn compute_line_score(
    line: &[VengeanceCard],
    status: PlayerRoundStatus,
    rules: &VengeanceRules,
    flip7_bonus_delta: i32,
) -> LineScoreBreakdown {
    let number_sum: i32 = line.iter().filter_map(|c| c.numeric_value()).sum();
    let had_div2 = line.contains(&VengeanceCard::Div2);
    let minus_total: i32 = line
        .iter()
        .filter_map(|c| match c {
            VengeanceCard::Minus { value } => Some(i32::from(*value)),
            _ => None,
        })
        .sum();

    let is_busted = status == PlayerRoundStatus::Busted;
    let is_flip7 = status == PlayerRoundStatus::Flip7;
    let zero_locked = holds_special_zero(line) && !is_flip7 && !is_busted;

    let round_delta = if is_busted || zero_locked {
        let mod_part = if rules.brutal_mode { -minus_total } else { 0 };
        mod_part + flip7_bonus_delta
    } else {
        let base = if had_div2 { number_sum / 2 } else { number_sum };
        base - minus_total + flip7_bonus_delta
    };

    LineScoreBreakdown {
        number_sum,
        had_div2,
        minus_total,
        flip7_bonus_delta,
        zero_locked,
        round_delta,
    }
}

pub(crate) fn projected_round_score(state: &VengeanceState, idx: usize) -> i32 {
    let bonus_delta = if state.flip7_player_idx == Some(idx)
        && state.flip7_subtract_target_idx.is_none()
        && state.statuses[idx] == PlayerRoundStatus::Flip7
    {
        state.rules.flip7_bonus
    } else if state.flip7_subtract_target_idx == Some(idx) {
        -state.rules.flip7_bonus
    } else {
        0
    };
    compute_line_score(
        &state.lines[idx],
        state.statuses[idx],
        &state.rules,
        bonus_delta,
    )
    .round_delta
}

fn seat_badge(line: &[VengeanceCard], status: PlayerRoundStatus) -> Option<String> {
    if status == PlayerRoundStatus::Flip7 {
        Some("FLIP 7!".to_owned())
    } else if status == PlayerRoundStatus::Busted {
        Some("BUSTED".to_owned())
    } else if holds_special_zero(line) {
        Some("ZERO LOCK".to_owned())
    } else if holds_lucky_13(line) {
        Some("LUCKY 13".to_owned())
    } else if status == PlayerRoundStatus::Stayed {
        Some("STAYED".to_owned())
    } else {
        None
    }
}

fn build_player_table_views(state: &VengeanceState) -> Vec<PlayerTableView> {
    state
        .players
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            let line = &state.lines[idx];
            let status = state.statuses[idx];
            let has_zero = holds_special_zero(line);
            PlayerTableView {
                id: p.id.clone(),
                name: p.name.clone(),
                avatar: p.avatar,
                is_bot: p.is_bot,
                status,
                cards: line.iter().copied().map(VengeanceCard::to_view).collect(),
                unique_number_count: unique_number_count(line),
                holds_special_zero: has_zero,
                holds_unlucky_7: holds_unlucky_7(line),
                holds_lucky_13: holds_lucky_13(line),
                must_hit: has_zero && status == PlayerRoundStatus::Active,
                projected_round_score: projected_round_score(state, idx),
                total_score: state.total_scores[idx],
                last_round_delta: state.last_round_deltas[idx],
                status_badge: seat_badge(line, status),
            }
        })
        .collect()
}

fn current_forced_draw(state: &VengeanceState) -> (Option<PlayerId>, u8) {
    for task in state.pending_stack.iter().rev() {
        if let PendingTask::ForcedDraw {
            target_idx,
            remaining,
        } = *task
            && remaining > 0
        {
            return (Some(state.players[target_idx].id.clone()), remaining);
        }
    }
    (None, 0)
}

fn pending_forced_draws_for(state: &VengeanceState) -> u8 {
    state
        .pending_stack
        .iter()
        .rev()
        .find_map(|t| match *t {
            PendingTask::ForcedDraw { remaining, .. } => Some(remaining),
            _ => None,
        })
        .unwrap_or(0)
}

fn build_pending_prompt(state: &VengeanceState) -> Option<PendingPrompt> {
    if state.phase != VengeancePhase::Playing {
        return None;
    }
    let forced_draws_remaining = pending_forced_draws_for(state);
    match state.pending_stack.last()? {
        PendingTask::AssignModifier { actor_idx, card } => {
            let actor = &state.players[*actor_idx];
            let valid_players = valid_modifier_target_indices(state)
                .into_iter()
                .map(|i| state.players[i].id.clone())
                .collect();
            let note = if state.rules.brutal_mode {
                "ANY player (including Stayed or Busted)"
            } else {
                "any unbusted player"
            };
            Some(PendingPrompt {
                kind: PendingPromptKind::AssignModifier,
                actor_id: actor.id.clone(),
                card: Some(card.to_view()),
                title: format!("Assign {}", card.label()),
                description: format!("{} must assign {} to {note}.", actor.name, card.label()),
                valid_players,
                valid_card_targets: Vec::new(),
                forced_draws_remaining,
                bonus_amount: None,
            })
        }
        PendingTask::AssignActionTarget { actor_idx, card } => {
            let actor = &state.players[*actor_idx];
            let valid_players = valid_unbusted_indices(state)
                .into_iter()
                .map(|i| state.players[i].id.clone())
                .collect();
            let count_txt = if *card == VengeanceCard::FlipFour {
                "flip 4 cards"
            } else {
                "flip 1 more card"
            };
            Some(PendingPrompt {
                kind: PendingPromptKind::AssignActionTarget,
                actor_id: actor.id.clone(),
                card: Some(card.to_view()),
                title: format!("{} — Pick Target", card.label()),
                description: format!(
                    "{} must force an unbusted player to {count_txt}.",
                    actor.name
                ),
                valid_players,
                valid_card_targets: Vec::new(),
                forced_draws_remaining,
                bonus_amount: None,
            })
        }
        PendingTask::ResolveSwap { actor_idx, card } => {
            let actor = &state.players[*actor_idx];
            let valid_players = state
                .players
                .iter()
                .enumerate()
                .filter(|(i, _)| !state.lines[*i].is_empty())
                .map(|(_, p)| p.id.clone())
                .collect();
            let valid_card_targets = collect_card_targets(state, None);
            Some(PendingPrompt {
                kind: PendingPromptKind::SwapCards,
                actor_id: actor.id.clone(),
                card: Some(card.to_view()),
                title: "Swap 2 Face-Up Cards".to_owned(),
                description: format!(
                    "{} must swap two face-up cards from different players.",
                    actor.name
                ),
                valid_players,
                valid_card_targets,
                forced_draws_remaining,
                bonus_amount: None,
            })
        }
        PendingTask::ResolveSteal { actor_idx, card } => {
            let actor = &state.players[*actor_idx];
            let valid_players = state
                .players
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != *actor_idx && !state.lines[*i].is_empty())
                .map(|(_, p)| p.id.clone())
                .collect();
            let valid_card_targets = collect_card_targets(state, Some(*actor_idx));
            Some(PendingPrompt {
                kind: PendingPromptKind::StealCard,
                actor_id: actor.id.clone(),
                card: Some(card.to_view()),
                title: "Steal a Face-Up Card".to_owned(),
                description: format!("{} must steal any opponent's face-up card.", actor.name),
                valid_players,
                valid_card_targets,
                forced_draws_remaining,
                bonus_amount: None,
            })
        }
        PendingTask::ResolveDiscard { actor_idx, card } => {
            let actor = &state.players[*actor_idx];
            let valid_players = state
                .players
                .iter()
                .enumerate()
                .filter(|(i, _)| !state.lines[*i].is_empty())
                .map(|(_, p)| p.id.clone())
                .collect();
            let valid_card_targets = collect_card_targets(state, None);
            Some(PendingPrompt {
                kind: PendingPromptKind::DiscardCard,
                actor_id: actor.id.clone(),
                card: Some(card.to_view()),
                title: "Discard a Face-Up Card".to_owned(),
                description: format!(
                    "{} must choose any face-up card on the table to discard.",
                    actor.name
                ),
                valid_players,
                valid_card_targets,
                forced_draws_remaining,
                bonus_amount: None,
            })
        }
        PendingTask::ResolveFlip7Bonus { winner_idx } => {
            let winner = &state.players[*winner_idx];
            let bonus = state.rules.flip7_bonus;
            let valid_players = state
                .players
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != *winner_idx)
                .map(|(_, p)| p.id.clone())
                .collect();
            Some(PendingPrompt {
                kind: PendingPromptKind::Flip7Bonus,
                actor_id: winner.id.clone(),
                card: None,
                title: "Brutal Flip 7 Bonus".to_owned(),
                description: format!(
                    "BRUTAL MODE: {} hit FLIP 7! Take +{bonus} or give -{bonus} to an opponent.",
                    winner.name
                ),
                valid_players,
                valid_card_targets: Vec::new(),
                forced_draws_remaining: 0,
                bonus_amount: Some(bonus),
            })
        }
        PendingTask::InitialDeal { .. } | PendingTask::ForcedDraw { .. } => None,
    }
}

fn collect_card_targets(
    state: &VengeanceState,
    exclude_idx: Option<usize>,
) -> Vec<CardTargetOption> {
    let mut out = Vec::new();
    for (p_idx, player) in state.players.iter().enumerate() {
        if exclude_idx == Some(p_idx) {
            continue;
        }
        for (card_idx, &card) in state.lines[p_idx].iter().enumerate() {
            out.push(CardTargetOption {
                player_id: player.id.clone(),
                card_idx,
                card: card.to_view(),
            });
        }
    }
    out
}

pub(crate) fn valid_modifier_target_indices(state: &VengeanceState) -> Vec<usize> {
    state
        .players
        .iter()
        .enumerate()
        .filter(|(i, _)| state.rules.brutal_mode || state.statuses[*i] != PlayerRoundStatus::Busted)
        .map(|(i, _)| i)
        .collect()
}

pub(crate) fn valid_unbusted_indices(state: &VengeanceState) -> Vec<usize> {
    state
        .players
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            matches!(
                state.statuses[*i],
                PlayerRoundStatus::Active | PlayerRoundStatus::Stayed
            )
        })
        .map(|(i, _)| i)
        .collect()
}

fn player_index(state: &VengeanceState, player_id: &PlayerId) -> Option<usize> {
    state.players.iter().position(|p| &p.id == player_id)
}

fn enqueue_initial_deal(state: &mut VengeanceState) {
    let count = state.players.len();
    for offset in (0..count).rev() {
        let player_idx = (state.round_starter_idx + offset) % count;
        state
            .pending_stack
            .push(PendingTask::InitialDeal { player_idx });
    }
}

fn draw_card(state: &mut VengeanceState, events: &mut Vec<GameEvent>) -> Option<VengeanceCard> {
    if state.deck.is_empty() && !state.discard.is_empty() {
        let reshuffle_seed = state
            .rng_seed
            .wrapping_add(state.shuffle_counter.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        state.shuffle_counter = state.shuffle_counter.saturating_add(1);
        let mut rng = ChaCha8Rng::seed_from_u64(reshuffle_seed);
        let mut fresh = std::mem::take(&mut state.discard);
        fresh.shuffle(&mut rng);
        state.deck = fresh;
        events.push(GameEvent::public(
            "Reshuffled the discard pile into a fresh draw deck.",
            SfxCue::CardDeal,
        ));
    }
    state.deck.pop()
}

fn clear_pending_stack_to_discard(state: &mut VengeanceState) {
    for task in state.pending_stack.drain(..) {
        if let Some(card) = task.held_card() {
            state.discard.push(card);
        }
    }
}

fn prune_forced_draws_for(state: &mut VengeanceState, target_idx: usize) {
    state.pending_stack.retain(
        |task| !matches!(task, PendingTask::ForcedDraw { target_idx: t, .. } if *t == target_idx),
    );
}

fn set_banner(state: &mut VengeanceState, text: impl Into<String>, accent: impl Into<String>) {
    state.last_banner = Some((text.into(), accent.into()));
}

fn resolve_drawn_card(
    state: &mut VengeanceState,
    target_idx: usize,
    card: VengeanceCard,
    events: &mut Vec<GameEvent>,
) {
    let name = state.players[target_idx].name.clone();
    if card.is_modifier() {
        set_banner(
            state,
            format!("{name} drew {}! Pick a victim.", card.label()),
            card.accent_hex(),
        );
        events.push(GameEvent::public(
            format!("{name} drew modifier {}!", card.label()),
            SfxCue::AbilityTrigger,
        ));
        state.pending_stack.push(PendingTask::AssignModifier {
            actor_idx: target_idx,
            card,
        });
    } else if card.is_action() {
        set_banner(
            state,
            format!("{name} drew {}!", card.label()),
            card.accent_hex(),
        );
        events.push(
            GameEvent::public(
                format!("{name} drew action {}!", card.label()),
                SfxCue::AbilityTrigger,
            )
            .with_animation(platform_core::SceneAnimationHint::MoveCard {
                from: platform_core::SceneZone::Deck,
                to: platform_core::SceneZone::Hand {
                    player_id: state.players[target_idx].id.clone(),
                    slot: state.lines[target_idx].len(),
                },
                card_key: card.card_key(),
                face_up: true,
                count: 1,
            }),
        );
        let task = match card {
            VengeanceCard::JustOneMore | VengeanceCard::FlipFour => {
                PendingTask::AssignActionTarget {
                    actor_idx: target_idx,
                    card,
                }
            }
            VengeanceCard::Swap => PendingTask::ResolveSwap {
                actor_idx: target_idx,
                card,
            },
            VengeanceCard::Steal => PendingTask::ResolveSteal {
                actor_idx: target_idx,
                card,
            },
            VengeanceCard::Discard => PendingTask::ResolveDiscard {
                actor_idx: target_idx,
                card,
            },
            _ => unreachable!("card.is_action() covered all action variants"),
        };
        state.pending_stack.push(task);
    } else {
        let hit_flip7 = place_card_in_line(state, target_idx, card, events);
        if hit_flip7 {
            trigger_flip7(state, target_idx, events);
        }
    }
}

/// Adds a non-action card directly into `target_idx`'s line and resolves `Unlucky 7`,
/// `Special Zero` re-activation, and duplicate-number busting. Returns `true` if `target_idx`
/// now qualifies for Flip 7.
fn place_card_in_line(
    state: &mut VengeanceState,
    target_idx: usize,
    card: VengeanceCard,
    events: &mut Vec<GameEvent>,
) -> bool {
    let name = state.players[target_idx].name.clone();

    if card == VengeanceCard::Unlucky7 {
        let wiped = std::mem::take(&mut state.lines[target_idx]);
        let wiped_count = wiped.len();
        state.discard.extend(wiped);
        state.lines[target_idx].push(card);
        events.push(GameEvent::public(
            if wiped_count > 0 {
                format!(
                    "UNLUCKY 7! {name} discarded {wiped_count} card(s), keeping only Unlucky 7!"
                )
            } else {
                format!("{name} got Unlucky 7.")
            },
            SfxCue::Penalty,
        ));
        set_banner(state, format!("{name} hit UNLUCKY 7!"), "#ff4d6d");
        return false;
    }

    if card.is_number() {
        let key = number_key(card).expect("number card has a NumberKey");
        let already_busted = state.statuses[target_idx] == PlayerRoundStatus::Busted;
        let is_dup = line_contains_key(&state.lines[target_idx], key);
        state.lines[target_idx].push(card);

        if !already_busted && is_dup {
            state.statuses[target_idx] = PlayerRoundStatus::Busted;
            prune_forced_draws_for(state, target_idx);
            events.push(
                GameEvent::public(
                    format!("{name} matched a duplicate {} — BUSTED!", card.label()),
                    SfxCue::Bust,
                )
                .with_animation(platform_core::SceneAnimationHint::MoveCard {
                    from: platform_core::SceneZone::Deck,
                    to: platform_core::SceneZone::Hand {
                        player_id: state.players[target_idx].id.clone(),
                        slot: state.lines[target_idx].len().saturating_sub(1),
                    },
                    card_key: card.card_key(),
                    face_up: true,
                    count: 1,
                }),
            );
            set_banner(
                state,
                format!("{name} BUSTED on {}!", card.label()),
                "#e03131",
            );
            return false;
        }

        if !already_busted {
            if card == VengeanceCard::SpecialZero {
                if state.statuses[target_idx] == PlayerRoundStatus::Stayed {
                    state.statuses[target_idx] = PlayerRoundStatus::Active;
                }
                events.push(GameEvent::public(
                    format!("{name} holds The Zero — ZERO LOCK! Must hit until Flip 7 or bust!"),
                    SfxCue::Penalty,
                ));
                set_banner(state, format!("{name} is ZERO LOCKED!"), "#ff4d6d");
            } else if card == VengeanceCard::Lucky13 {
                events.push(GameEvent::public(
                    format!("{name} got Lucky 13! Safe alongside a regular 13."),
                    SfxCue::ButtonTap,
                ));
                set_banner(state, format!("{name} got LUCKY 13!"), "#ffd43b");
            }

            return unique_number_count(&state.lines[target_idx]) >= 7;
        }
        return false;
    }

    // Modifier card placed directly into a line (via AssignModifier, Steal, or Swap).
    state.lines[target_idx].push(card);
    false
}

fn trigger_flip7(state: &mut VengeanceState, winner_idx: usize, events: &mut Vec<GameEvent>) {
    state.statuses[winner_idx] = PlayerRoundStatus::Flip7;
    state.flip7_player_idx = Some(winner_idx);
    state.flip7_subtract_target_idx = None;
    clear_pending_stack_to_discard(state);

    let winner_name = state.players[winner_idx].name.clone();
    events.push(GameEvent::public(
        format!("FLIP 7! {winner_name} collected 7 unique numbers!"),
        SfxCue::FlipSeven,
    ));

    if state.rules.brutal_mode {
        state.active_player_idx = winner_idx;
        state
            .pending_stack
            .push(PendingTask::ResolveFlip7Bonus { winner_idx });
        let bonus = state.rules.flip7_bonus;
        set_banner(
            state,
            format!("BRUTAL FLIP 7! {winner_name}: +{bonus} self or -{bonus} rival!"),
            "#ff4d6d",
        );
    } else {
        set_banner(state, format!("{winner_name} HIT FLIP 7!"), "#ffd43b");
        events.extend(end_round(state, false));
    }
}

fn apply_pending_action(
    state: &mut VengeanceState,
    actor_idx: usize,
    task: PendingTask,
    action: VengeanceAction,
    events: &mut Vec<GameEvent>,
) -> Result<(), GameActionError> {
    match task {
        PendingTask::AssignModifier {
            actor_idx: expected,
            card,
        } => {
            if actor_idx != expected {
                return Err(GameActionError::NotYourTurn);
            }
            let VengeanceAction::AssignModifier { target_player } = action else {
                return Err(GameActionError::InvalidPhase(
                    "must assign the pending negative modifier".into(),
                ));
            };
            let target_idx = player_index(state, &target_player)
                .ok_or_else(|| GameActionError::InvalidTarget("unknown target player".into()))?;
            if !valid_modifier_target_indices(state).contains(&target_idx) {
                return Err(GameActionError::InvalidTarget(
                    "cannot assign modifier to a busted player unless Brutal Mode is enabled"
                        .into(),
                ));
            }
            state.pending_stack.pop();
            state.lines[target_idx].push(card);
            let actor_name = &state.players[actor_idx].name;
            let target_name = &state.players[target_idx].name;
            events.push(GameEvent::public(
                format!("{actor_name} slapped {} onto {target_name}!", card.label()),
                SfxCue::Penalty,
            ));
            set_banner(
                state,
                format!("{target_name} took {}!", card.label()),
                card.accent_hex(),
            );
            Ok(())
        }
        PendingTask::AssignActionTarget {
            actor_idx: expected,
            card,
        } => {
            if actor_idx != expected {
                return Err(GameActionError::NotYourTurn);
            }
            let VengeanceAction::AssignActionTarget { target_player } = action else {
                return Err(GameActionError::InvalidPhase(
                    "must pick a target for the pending action card".into(),
                ));
            };
            let target_idx = player_index(state, &target_player)
                .ok_or_else(|| GameActionError::InvalidTarget("unknown target player".into()))?;
            if !valid_unbusted_indices(state).contains(&target_idx) {
                return Err(GameActionError::InvalidTarget(
                    "target player must be active or stayed".into(),
                ));
            }
            state.pending_stack.pop();
            state.discard.push(card);
            let remaining = if card == VengeanceCard::FlipFour {
                4
            } else {
                1
            };
            let actor_name = &state.players[actor_idx].name;
            let target_name = &state.players[target_idx].name;
            events.push(GameEvent::public(
                format!(
                    "{actor_name} played {} on {target_name} — forced to flip {remaining}!",
                    card.label()
                ),
                SfxCue::DrawPenalty,
            ));
            set_banner(
                state,
                format!("{target_name}: forced to flip {remaining}!"),
                card.accent_hex(),
            );
            state.pending_stack.push(PendingTask::ForcedDraw {
                target_idx,
                remaining,
            });
            Ok(())
        }
        PendingTask::ResolveSwap {
            actor_idx: expected,
            card,
        } => {
            if actor_idx != expected {
                return Err(GameActionError::NotYourTurn);
            }
            let VengeanceAction::ResolveSwap {
                player_a,
                card_a_idx,
                player_b,
                card_b_idx,
            } = action
            else {
                return Err(GameActionError::InvalidPhase(
                    "must resolve Swap by selecting two cards from different players".into(),
                ));
            };
            let idx_a = player_index(state, &player_a)
                .ok_or_else(|| GameActionError::InvalidTarget("unknown player_a".into()))?;
            let idx_b = player_index(state, &player_b)
                .ok_or_else(|| GameActionError::InvalidTarget("unknown player_b".into()))?;
            if idx_a == idx_b {
                return Err(GameActionError::InvalidTarget(
                    "swap requires cards from two different players".into(),
                ));
            }
            if card_a_idx >= state.lines[idx_a].len() {
                return Err(GameActionError::InvalidTarget(format!(
                    "card_a_idx {card_a_idx} out of bounds"
                )));
            }
            if card_b_idx >= state.lines[idx_b].len() {
                return Err(GameActionError::InvalidTarget(format!(
                    "card_b_idx {card_b_idx} out of bounds"
                )));
            }

            state.pending_stack.pop();
            state.discard.push(card);

            let card_a = state.lines[idx_a].remove(card_a_idx);
            let card_b = state.lines[idx_b].remove(card_b_idx);
            let name_a = state.players[idx_a].name.clone();
            let name_b = state.players[idx_b].name.clone();
            events.push(GameEvent::public(
                format!(
                    "{} swapped {name_a}'s {} with {name_b}'s {}!",
                    state.players[actor_idx].name,
                    card_a.label(),
                    card_b.label()
                ),
                SfxCue::CardSwap,
            ));
            set_banner(
                state,
                format!("SWAP: {} ↔ {}", card_a.label(), card_b.label()),
                card.accent_hex(),
            );

            let a_flip7 = place_card_in_line(state, idx_a, card_b, events);
            let b_flip7 = place_card_in_line(state, idx_b, card_a, events);
            if a_flip7 && idx_a == actor_idx {
                trigger_flip7(state, idx_a, events);
            } else if b_flip7 && idx_b == actor_idx {
                trigger_flip7(state, idx_b, events);
            } else if a_flip7 {
                trigger_flip7(state, idx_a, events);
            } else if b_flip7 {
                trigger_flip7(state, idx_b, events);
            }
            Ok(())
        }
        PendingTask::ResolveSteal {
            actor_idx: expected,
            card,
        } => {
            if actor_idx != expected {
                return Err(GameActionError::NotYourTurn);
            }
            let VengeanceAction::ResolveSteal {
                target_player,
                card_idx,
            } = action
            else {
                return Err(GameActionError::InvalidPhase(
                    "must resolve Steal by choosing an opponent's card".into(),
                ));
            };
            let target_idx = player_index(state, &target_player)
                .ok_or_else(|| GameActionError::InvalidTarget("unknown target player".into()))?;
            if target_idx == actor_idx {
                return Err(GameActionError::InvalidTarget(
                    "cannot steal from yourself".into(),
                ));
            }
            if card_idx >= state.lines[target_idx].len() {
                return Err(GameActionError::InvalidTarget(format!(
                    "card_idx {card_idx} out of bounds"
                )));
            }

            state.pending_stack.pop();
            state.discard.push(card);

            let stolen = state.lines[target_idx].remove(card_idx);
            let actor_name = state.players[actor_idx].name.clone();
            let target_name = state.players[target_idx].name.clone();
            events.push(GameEvent::public(
                format!("{actor_name} stole {} from {target_name}!", stolen.label()),
                SfxCue::CardSwap,
            ));
            set_banner(
                state,
                format!("{actor_name} stole {}!", stolen.label()),
                card.accent_hex(),
            );
            if place_card_in_line(state, actor_idx, stolen, events) {
                trigger_flip7(state, actor_idx, events);
            }
            Ok(())
        }
        PendingTask::ResolveDiscard {
            actor_idx: expected,
            card,
        } => {
            if actor_idx != expected {
                return Err(GameActionError::NotYourTurn);
            }
            let VengeanceAction::ResolveDiscard {
                target_player,
                card_idx,
            } = action
            else {
                return Err(GameActionError::InvalidPhase(
                    "must resolve Discard by choosing a face-up card".into(),
                ));
            };
            let target_idx = player_index(state, &target_player)
                .ok_or_else(|| GameActionError::InvalidTarget("unknown target player".into()))?;
            if card_idx >= state.lines[target_idx].len() {
                return Err(GameActionError::InvalidTarget(format!(
                    "card_idx {card_idx} out of bounds"
                )));
            }

            state.pending_stack.pop();
            state.discard.push(card);

            let trashed = state.lines[target_idx].remove(card_idx);
            state.discard.push(trashed);
            let actor_name = &state.players[actor_idx].name;
            let target_name = &state.players[target_idx].name;
            events.push(GameEvent::public(
                format!(
                    "{actor_name} discarded {target_name}'s {}!",
                    trashed.label()
                ),
                SfxCue::Penalty,
            ));
            set_banner(
                state,
                format!("Trashed {target_name}'s {}!", trashed.label()),
                card.accent_hex(),
            );
            Ok(())
        }
        PendingTask::ResolveFlip7Bonus { winner_idx } => {
            if actor_idx != winner_idx {
                return Err(GameActionError::NotYourTurn);
            }
            let VengeanceAction::ResolveFlip7Bonus { subtract_target } = action else {
                return Err(GameActionError::InvalidPhase(
                    "must choose Flip 7 bonus target in Brutal Mode".into(),
                ));
            };
            if let Some(ref target_id) = subtract_target {
                let target_idx = player_index(state, target_id).ok_or_else(|| {
                    GameActionError::InvalidTarget("unknown subtract_target player".into())
                })?;
                if target_idx == winner_idx {
                    return Err(GameActionError::InvalidTarget(
                        "pass subtract_target: null to take the bonus yourself".into(),
                    ));
                }
                state.pending_stack.pop();
                state.flip7_subtract_target_idx = Some(target_idx);
                let bonus = state.rules.flip7_bonus;
                let winner_name = &state.players[winner_idx].name;
                let target_name = &state.players[target_idx].name;
                events.push(GameEvent::public(
                    format!("BRUTAL FLIP 7! {winner_name} subtracted {bonus} from {target_name}!"),
                    SfxCue::Penalty,
                ));
            } else {
                state.pending_stack.pop();
                state.flip7_subtract_target_idx = None;
                let bonus = state.rules.flip7_bonus;
                let winner_name = &state.players[winner_idx].name;
                events.push(GameEvent::public(
                    format!("{winner_name} took the +{bonus} Flip 7 bonus!"),
                    SfxCue::FlipSeven,
                ));
            }
            events.extend(end_round(state, false));
            Ok(())
        }
        PendingTask::InitialDeal { .. } | PendingTask::ForcedDraw { .. } => {
            Err(GameActionError::InvalidPhase(
                "internal pending draw task should have drained automatically".into(),
            ))
        }
    }
}

fn drain_pending_tasks(state: &mut VengeanceState, events: &mut Vec<GameEvent>) {
    loop {
        if state.phase != VengeancePhase::Playing {
            break;
        }
        let Some(task) = state.pending_stack.pop() else {
            // No pending tasks remain: check if round should end or advance turn.
            if !state.statuses.contains(&PlayerRoundStatus::Active) {
                events.extend(end_round(state, false));
                break;
            }
            if state.needs_initial_starter {
                state.needs_initial_starter = false;
                if let Some(idx) = first_active_from(state, state.round_starter_idx) {
                    state.active_player_idx = idx;
                    state.turn_owner_idx = idx;
                }
            } else if state.advance_turn_when_idle {
                state.advance_turn_when_idle = false;
                let next_start = (state.turn_owner_idx + 1) % state.players.len();
                if let Some(idx) = first_active_from(state, next_start) {
                    state.active_player_idx = idx;
                    state.turn_owner_idx = idx;
                }
            }
            break;
        };

        match task {
            PendingTask::InitialDeal { player_idx } => {
                if state.statuses[player_idx] != PlayerRoundStatus::Active {
                    continue;
                }
                let Some(card) = draw_card(state, events) else {
                    clear_pending_stack_to_discard(state);
                    events.extend(end_round(state, true));
                    break;
                };
                resolve_drawn_card(state, player_idx, card, events);
            }
            PendingTask::ForcedDraw {
                target_idx,
                remaining,
            } => {
                if remaining == 0
                    || matches!(
                        state.statuses[target_idx],
                        PlayerRoundStatus::Busted | PlayerRoundStatus::Flip7
                    )
                {
                    continue;
                }
                if remaining > 1 {
                    state.pending_stack.push(PendingTask::ForcedDraw {
                        target_idx,
                        remaining: remaining - 1,
                    });
                }
                let Some(card) = draw_card(state, events) else {
                    clear_pending_stack_to_discard(state);
                    events.push(GameEvent::public(
                        "Deck exhausted during forced flip — ending round.".to_owned(),
                        SfxCue::RoundEnd,
                    ));
                    events.extend(end_round(state, true));
                    break;
                };
                let target_name = state.players[target_idx].name.clone();
                events.push(GameEvent::public(
                    format!("{target_name} is forced to flip {}!", card.label()),
                    SfxCue::CardFlip,
                ));
                resolve_drawn_card(state, target_idx, card, events);
            }
            PendingTask::AssignModifier { actor_idx, card } => {
                if valid_modifier_target_indices(state).is_empty() {
                    state.discard.push(card);
                    events.push(GameEvent::public(
                        format!("No eligible targets for {} — discarded.", card.label()),
                        SfxCue::ButtonTap,
                    ));
                    continue;
                }
                state.active_player_idx = actor_idx;
                state
                    .pending_stack
                    .push(PendingTask::AssignModifier { actor_idx, card });
                break;
            }
            PendingTask::AssignActionTarget { actor_idx, card } => {
                if valid_unbusted_indices(state).is_empty() {
                    state.discard.push(card);
                    events.push(GameEvent::public(
                        format!("No unbusted targets for {} — discarded.", card.label()),
                        SfxCue::ButtonTap,
                    ));
                    continue;
                }
                state.active_player_idx = actor_idx;
                state
                    .pending_stack
                    .push(PendingTask::AssignActionTarget { actor_idx, card });
                break;
            }
            PendingTask::ResolveSwap { actor_idx, card } => {
                let players_with_cards = state.lines.iter().filter(|l| !l.is_empty()).count();
                if players_with_cards < 2 {
                    state.discard.push(card);
                    events.push(GameEvent::public(
                        "Not enough face-up cards to swap — Swap discarded.".to_owned(),
                        SfxCue::ButtonTap,
                    ));
                    continue;
                }
                state.active_player_idx = actor_idx;
                state
                    .pending_stack
                    .push(PendingTask::ResolveSwap { actor_idx, card });
                break;
            }
            PendingTask::ResolveSteal { actor_idx, card } => {
                let any_other_cards = state
                    .lines
                    .iter()
                    .enumerate()
                    .any(|(i, l)| i != actor_idx && !l.is_empty());
                if !any_other_cards {
                    state.discard.push(card);
                    events.push(GameEvent::public(
                        "No valid cards to steal — Steal discarded.".to_owned(),
                        SfxCue::ButtonTap,
                    ));
                    continue;
                }
                state.active_player_idx = actor_idx;
                state
                    .pending_stack
                    .push(PendingTask::ResolveSteal { actor_idx, card });
                break;
            }
            PendingTask::ResolveDiscard { actor_idx, card } => {
                let any_cards = state.lines.iter().any(|l| !l.is_empty());
                if !any_cards {
                    state.discard.push(card);
                    events.push(GameEvent::public(
                        "No face-up cards to discard — Discard discarded.".to_owned(),
                        SfxCue::ButtonTap,
                    ));
                    continue;
                }
                state.active_player_idx = actor_idx;
                state
                    .pending_stack
                    .push(PendingTask::ResolveDiscard { actor_idx, card });
                break;
            }
            PendingTask::ResolveFlip7Bonus { winner_idx } => {
                state.active_player_idx = winner_idx;
                state
                    .pending_stack
                    .push(PendingTask::ResolveFlip7Bonus { winner_idx });
                break;
            }
        }
    }
}

fn first_active_from(state: &VengeanceState, start: usize) -> Option<usize> {
    let count = state.players.len();
    for offset in 0..count {
        let idx = (start + offset) % count;
        if state.statuses[idx] == PlayerRoundStatus::Active {
            return Some(idx);
        }
    }
    None
}

fn end_round(state: &mut VengeanceState, deck_exhausted: bool) -> Vec<GameEvent> {
    clear_pending_stack_to_discard(state);
    state.advance_turn_when_idle = false;
    state.needs_initial_starter = false;

    let count = state.players.len();
    let mut breakdowns = Vec::with_capacity(count);
    let mut max_delta = i32::MIN;

    for idx in 0..count {
        let flip7_bonus_delta =
            if state.flip7_player_idx == Some(idx) && state.flip7_subtract_target_idx.is_none() {
                state.rules.flip7_bonus
            } else if state.flip7_subtract_target_idx == Some(idx) {
                -state.rules.flip7_bonus
            } else {
                0
            };
        let bd = compute_line_score(
            &state.lines[idx],
            state.statuses[idx],
            &state.rules,
            flip7_bonus_delta,
        );
        if bd.round_delta > max_delta {
            max_delta = bd.round_delta;
        }
        breakdowns.push(bd);
    }

    let mut player_results = Vec::with_capacity(count);
    for (idx, player) in state.players.iter().enumerate() {
        let bd = breakdowns[idx];
        state.last_round_deltas[idx] = bd.round_delta;
        let raw_total = state.total_scores[idx] + bd.round_delta;
        let new_total = if state.rules.brutal_mode {
            raw_total
        } else {
            raw_total.max(0)
        };
        state.total_scores[idx] = new_total;

        player_results.push(PlayerRoundResult {
            player_id: player.id.clone(),
            name: player.name.clone(),
            status: state.statuses[idx],
            cards: state.lines[idx]
                .iter()
                .copied()
                .map(VengeanceCard::to_view)
                .collect(),
            number_sum: bd.number_sum,
            had_div2: bd.had_div2,
            minus_total: bd.minus_total,
            flip7_bonus_delta: bd.flip7_bonus_delta,
            zero_locked: bd.zero_locked,
            round_delta: bd.round_delta,
            new_total,
            is_round_winner: bd.round_delta == max_delta,
        });
    }

    state.last_round_summary = Some(RoundSummary {
        round_number: state.round_number,
        flip7_player_id: state.flip7_player_idx.map(|i| state.players[i].id.clone()),
        flip7_subtract_target: state
            .flip7_subtract_target_idx
            .map(|i| state.players[i].id.clone()),
        deck_exhausted,
        player_results,
    });

    let game_over = match state.rules.end_mode {
        VengeanceEndMode::ScoreLimit => state
            .total_scores
            .iter()
            .any(|&score| score >= state.rules.target_score),
        VengeanceEndMode::FixedRounds => state.round_number >= u16::from(state.rules.fixed_rounds),
    };

    if game_over {
        state.phase = VengeancePhase::GameOver;
        let max_total = state.total_scores.iter().copied().max().unwrap_or(0);
        state.winner_ids = state
            .players
            .iter()
            .enumerate()
            .filter(|(i, _)| state.total_scores[*i] == max_total)
            .map(|(_, p)| p.id.clone())
            .collect();
        let winner_names: Vec<&str> = state
            .players
            .iter()
            .filter(|p| state.winner_ids.contains(&p.id))
            .map(|p| p.name.as_str())
            .collect();
        vec![GameEvent::public(
            format!(
                "Match over! Winner: {} ({max_total} pts)!",
                winner_names.join(" & ")
            ),
            SfxCue::Victory,
        )]
    } else {
        state.phase = VengeancePhase::RoundEnd;
        vec![GameEvent::public(
            format!("Round {} complete! Tallying scores...", state.round_number),
            SfxCue::RoundEnd,
        )]
    }
}
