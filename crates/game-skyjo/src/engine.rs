use crate::bot::bot_decide;
use crate::rules::{GAME_ID, SkyjoEndMode, SkyjoRules, built_in_presets, rule_schema};
use crate::types::{
    GRID_COLS, GRID_ROWS, GRID_SIZE, PlayerRoundResult, PlayerTableView, RoundSummary, SkyjoAction,
    SkyjoPhase, SkyjoPlayerView, SkyjoTvView, TurnStage, VisibleGridSlot, card_accent_hex,
    card_key,
};
use platform_core::{
    CardKeySpec, GameActionError, GameDescriptor, GameEvent, GameModule, PlayerId, PlayerInfo,
    RuleValue, SceneCard, SceneSeat, SceneStanding, SeatCardLayout, SfxCue, TableSceneSpec,
};
use rand::SeedableRng;
use rand::seq::SliceRandom;
use rand_chacha::ChaCha8Rng;
use std::collections::BTreeMap;

/// Minimum and maximum seats supported by Skyjo.
pub const MIN_PLAYERS: usize = 2;
pub const MAX_PLAYERS: usize = 8;

/// Single slot inside a player's 3×4 Skyjo grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridSlot {
    Hidden(i8),
    FaceUp(i8),
    Cleared,
}

impl GridSlot {
    pub fn is_hidden(self) -> bool {
        matches!(self, Self::Hidden(_))
    }

    pub fn is_face_up(self) -> bool {
        matches!(self, Self::FaceUp(_))
    }

    pub fn is_cleared(self) -> bool {
        matches!(self, Self::Cleared)
    }

    pub fn face_up_value(self) -> Option<i8> {
        match self {
            Self::FaceUp(v) => Some(v),
            Self::Hidden(_) | Self::Cleared => None,
        }
    }

    pub fn raw_value(self) -> Option<i8> {
        match self {
            Self::Hidden(v) | Self::FaceUp(v) => Some(v),
            Self::Cleared => None,
        }
    }
}

/// Complete authoritative state for a Skyjo match.
#[derive(Debug, Clone)]
pub struct SkyjoState {
    pub rules: SkyjoRules,
    pub players: Vec<PlayerInfo>,
    pub phase: SkyjoPhase,
    pub round_number: u16,
    pub round_seed: u64,
    pub reshuffle_count: u64,
    pub deck: Vec<i8>,
    pub discard: Vec<i8>,
    /// Per-player 3×4 row-major grid (`col = idx % 4`, `row = idx / 4`).
    pub grids: Vec<Vec<GridSlot>>,
    pub columns_cleared_this_round: Vec<u8>,
    pub total_scores: Vec<i32>,
    pub last_round_scores: Vec<i32>,
    pub initial_revealed_count: Vec<u8>,
    pub active_player_idx: usize,
    pub turn_stage: TurnStage,
    pub turns_completed: u32,
    pub drawn_card: Option<i8>,
    pub drawn_from_discard: bool,
    pub opener_idx: Option<usize>,
    pub final_turns_left: usize,
    pub last_round_summary: Option<RoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}

/// Builds the official 150-card Magilano Skyjo deck:
/// 5× `-2`, 10× `-1`, 15× `0`, and 10× each of `1..=12`.
pub fn build_standard_deck() -> Vec<i8> {
    let mut deck = Vec::with_capacity(150);
    deck.extend([-2i8; 5]);
    deck.extend([-1i8; 10]);
    deck.extend([0i8; 15]);
    for value in 1..=12i8 {
        deck.extend([value; 10]);
    }
    debug_assert_eq!(deck.len(), 150);
    deck
}

/// Unit plugin implementing [`GameModule`] for Skyjo.
#[derive(Debug, Default, Clone, Copy)]
pub struct SkyjoGame;

impl GameModule for SkyjoGame {
    type State = SkyjoState;
    type Action = SkyjoAction;
    type PlayerView = SkyjoPlayerView;
    type TvView = SkyjoTvView;

    fn descriptor(&self) -> GameDescriptor {
        let mut card_keys = Vec::with_capacity(16);
        card_keys.push(CardKeySpec::new("back", "Card Back", "Back"));
        for v in -2..=12i8 {
            let category = match v {
                -2 | -1 => "Negative",
                0 => "Zero",
                1..=4 => "Low",
                5..=8 => "Medium",
                _ => "High",
            };
            card_keys.push(CardKeySpec::new(card_key(v), v.to_string(), category));
        }

        GameDescriptor {
            id: GAME_ID.into(),
            name: "Skyjo".into(),
            tagline: "Flip, swap, clear matching columns, and chase the lowest score.".into(),
            min_players: MIN_PLAYERS,
            max_players: MAX_PLAYERS,
            rule_schema: rule_schema(),
            default_rules: SkyjoRules::default().to_map(),
            built_in_presets: built_in_presets(),
            card_keys,
        }
    }

    fn validate_rules(&self, rules: &BTreeMap<String, RuleValue>) -> Result<(), String> {
        SkyjoRules::from_map(rules).map(|_| ())
    }

    fn new_match(
        &self,
        players: &[PlayerInfo],
        rules: &BTreeMap<String, RuleValue>,
        seed: u64,
    ) -> Result<Self::State, String> {
        if players.len() < MIN_PLAYERS || players.len() > MAX_PLAYERS {
            return Err(format!(
                "Skyjo requires {MIN_PLAYERS}..={MAX_PLAYERS} players, got {}",
                players.len()
            ));
        }
        let parsed_rules = SkyjoRules::from_map(rules)?;
        let count = players.len();
        let (deck, grids) = deal_round(count, seed);

        Ok(SkyjoState {
            rules: parsed_rules,
            players: players.to_vec(),
            phase: SkyjoPhase::InitialReveal,
            round_number: 1,
            round_seed: seed,
            reshuffle_count: 0,
            deck,
            discard: Vec::new(),
            grids,
            columns_cleared_this_round: vec![0; count],
            total_scores: vec![0; count],
            last_round_scores: vec![0; count],
            initial_revealed_count: vec![0; count],
            active_player_idx: 0,
            turn_stage: TurnStage::ChooseAction,
            turns_completed: 0,
            drawn_card: None,
            drawn_from_discard: false,
            opener_idx: None,
            final_turns_left: 0,
            last_round_summary: None,
            winner_ids: Vec::new(),
        })
    }

    fn apply_action(
        &self,
        state: &mut Self::State,
        player_id: &PlayerId,
        action: Self::Action,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        match state.phase {
            SkyjoPhase::InitialReveal => apply_initial_reveal_action(state, player_id, action),
            SkyjoPhase::Playing => apply_playing_action(state, player_id, action),
            SkyjoPhase::RoundEnd => Err(GameActionError::InvalidPhase(
                "round has ended; start the next round".into(),
            )),
            SkyjoPhase::GameOver => Err(GameActionError::InvalidPhase(
                "match is already over".into(),
            )),
        }
    }

    fn start_next_round(
        &self,
        state: &mut Self::State,
        seed: u64,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        if state.phase != SkyjoPhase::RoundEnd {
            return Err(GameActionError::InvalidPhase(
                "can only start next round from round_end phase".into(),
            ));
        }

        let count = state.players.len();
        let (deck, grids) = deal_round(count, seed);

        state.round_number = state.round_number.saturating_add(1);
        state.round_seed = seed;
        state.reshuffle_count = 0;
        state.deck = deck;
        state.discard.clear();
        state.grids = grids;
        state.columns_cleared_this_round = vec![0; count];
        state.initial_revealed_count = vec![0; count];
        state.active_player_idx = 0;
        state.turn_stage = TurnStage::ChooseAction;
        state.turns_completed = 0;
        state.drawn_card = None;
        state.drawn_from_discard = false;
        state.opener_idx = None;
        state.final_turns_left = 0;
        state.phase = SkyjoPhase::InitialReveal;

        Ok(vec![GameEvent::public(
            format!(
                "Round {} begins! Flip 2 cards face-up to determine who goes first.",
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
        let active_player_id = (state.phase == SkyjoPhase::Playing)
            .then(|| state.players[state.active_player_idx].id.clone());
        let is_active_viewer = viewer.is_some() && viewer == active_player_id.as_ref();
        let drawn_card = if is_active_viewer
            && matches!(
                state.turn_stage,
                TurnStage::DecideDrawnCard | TurnStage::PlaceDiscardCard
            ) {
            state.drawn_card
        } else {
            None
        };
        let drawn_discard_card = if state.drawn_from_discard {
            state.drawn_card
        } else {
            None
        };

        let (viewer_initial_reveals_remaining, viewer_ready) = viewer
            .and_then(|v| state.players.iter().position(|p| &p.id == v))
            .map(|idx| {
                let done = state.initial_revealed_count[idx];
                let ready = done >= 2;
                let remaining = if state.phase == SkyjoPhase::InitialReveal && !ready {
                    2u8.saturating_sub(done)
                } else {
                    0
                };
                (remaining, ready)
            })
            .unwrap_or((0, false));

        SkyjoPlayerView {
            phase: state.phase,
            round_number: state.round_number,
            rules: state.rules.clone(),
            deck_count: state.deck.len(),
            discard_top: state.discard.last().copied(),
            discard_count: state.discard.len(),
            active_player_id,
            turn_stage: state.turn_stage,
            opener_id: state.opener_idx.map(|i| state.players[i].id.clone()),
            final_turns_left: state.opener_idx.map(|_| state.final_turns_left),
            drawn_card,
            drawn_from_discard: state.drawn_from_discard,
            drawn_discard_card,
            grid_cols: GRID_COLS as u8,
            grid_rows: GRID_ROWS as u8,
            players: build_player_table_views(state),
            viewer_id: viewer.cloned(),
            viewer_initial_reveals_remaining,
            viewer_ready,
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_for_tv(&self, state: &Self::State) -> Self::TvView {
        let active_player_id = (state.phase == SkyjoPhase::Playing)
            .then(|| state.players[state.active_player_idx].id.clone());
        let drawn_discard_card = if state.drawn_from_discard {
            state.drawn_card
        } else {
            None
        };

        SkyjoTvView {
            phase: state.phase,
            round_number: state.round_number,
            rules: state.rules.clone(),
            deck_count: state.deck.len(),
            discard_top: state.discard.last().copied(),
            discard_count: state.discard.len(),
            active_player_id,
            turn_stage: state.turn_stage,
            opener_id: state.opener_idx.map(|i| state.players[i].id.clone()),
            final_turns_left: state.opener_idx.map(|_| state.final_turns_left),
            active_has_drawn_card: state.drawn_card.is_some(),
            drawn_from_discard: state.drawn_from_discard,
            drawn_discard_card,
            grid_cols: GRID_COLS as u8,
            grid_rows: GRID_ROWS as u8,
            players: build_player_table_views(state),
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_table_scene(&self, state: &Self::State) -> TableSceneSpec {
        let phase_label = match state.phase {
            SkyjoPhase::InitialReveal => "FLIP 2 CARDS".to_owned(),
            SkyjoPhase::Playing => match state.turn_stage {
                TurnStage::ChooseAction => "CHOOSE ACTION".to_owned(),
                TurnStage::DecideDrawnCard => "SWAP OR DISCARD".to_owned(),
                TurnStage::PlaceDiscardCard => "PLACE DISCARD".to_owned(),
            },
            SkyjoPhase::RoundEnd => "ROUND END".to_owned(),
            SkyjoPhase::GameOver => "GAME OVER".to_owned(),
        };

        let (banner_text, banner_accent_hex) = if state.phase == SkyjoPhase::Playing
            && let Some(oidx) = state.opener_idx
        {
            let opener = &state.players[oidx].name;
            (
                Some(format!(
                    "{opener} FINISHED! ({} final turn(s) left)",
                    state.final_turns_left
                )),
                Some("#ff5757".to_owned()),
            )
        } else {
            (None, None)
        };

        let discard_top = state
            .discard
            .last()
            .copied()
            .map(|v| skyjo_scene_card(v, None));

        // Show the active player's drawn card floating in front of them — face-down if drawn secretly from deck!
        let center_cards = if state.phase == SkyjoPhase::Playing
            && let Some(drawn_val) = state.drawn_card
        {
            let active_id = state.players[state.active_player_idx].id.clone();
            let card = if state.drawn_from_discard {
                skyjo_scene_card(drawn_val, Some(active_id))
            } else {
                SceneCard::face_down(Some(active_id))
            };
            vec![card.with_selected(true).with_highlighted(true)]
        } else {
            Vec::new()
        };

        let seats: Vec<platform_core::SceneSeat> = state
            .players
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let is_active =
                    state.phase == SkyjoPhase::Playing && idx == state.active_player_idx;
                let is_opener = state.opener_idx == Some(idx);
                let cards = state.grids[idx]
                    .iter()
                    .map(|slot| match *slot {
                        GridSlot::Hidden(_) => SceneCard::face_down(Some(p.id.clone())),
                        GridSlot::FaceUp(v) => skyjo_scene_card(v, Some(p.id.clone())),
                        GridSlot::Cleared => cleared_scene_card(Some(p.id.clone())),
                    })
                    .collect();

                let status_badge = if is_opener {
                    Some("FIRST OUT".to_owned())
                } else if state.phase == SkyjoPhase::InitialReveal
                    && state.initial_revealed_count[idx] >= 2
                {
                    Some("READY".to_owned())
                } else {
                    None
                };

                let visible_sum: i32 = state.grids[idx]
                    .iter()
                    .filter_map(|s| match *s {
                        GridSlot::FaceUp(v) => Some(i32::from(v)),
                        _ => None,
                    })
                    .sum();
                let score_label =
                    if matches!(state.phase, SkyjoPhase::InitialReveal | SkyjoPhase::Playing) {
                        format!("V{visible_sum} · {} pts", state.total_scores[idx])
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
                    is_highlighted: is_opener,
                    status_badge,
                    score_label,
                    layout: SeatCardLayout::Grid {
                        cols: GRID_COLS as u8,
                        rows: GRID_ROWS as u8,
                    },
                    cards,
                }
            })
            .collect();

        let standings = if let Some(summary) = &state.last_round_summary {
            let mut entries: Vec<SceneStanding> = summary
                .player_results
                .iter()
                .map(|r| {
                    let is_opener = summary.opener_id.as_ref() == Some(&r.player_id);
                    let badge = if r.doubled {
                        "DOUBLED!".to_owned()
                    } else if is_opener {
                        "FIRST OUT".to_owned()
                    } else if r.columns_cleared == 1 {
                        "1 COL".to_owned()
                    } else if r.columns_cleared > 1 {
                        format!("{} COLS", r.columns_cleared)
                    } else {
                        String::new()
                    };
                    let delta_label = if r.doubled {
                        format!("+{} ({}x2)", r.round_delta, r.raw_sum)
                    } else if r.round_delta > 0 {
                        format!("+{}", r.round_delta)
                    } else {
                        r.round_delta.to_string()
                    };
                    let is_winner = if state.phase == SkyjoPhase::GameOver {
                        state.winner_ids.contains(&r.player_id)
                    } else {
                        r.is_winner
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
                        is_winner,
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
                    score: state.total_scores[idx],
                    delta_label: String::new(),
                    badge: String::new(),
                    is_winner: state.winner_ids.contains(&p.id),
                })
                .collect();
            entries.sort_by_key(|s| s.score);
            entries
        };

        let double_label = if state.rules.double_opener_penalty {
            "On"
        } else {
            "Off"
        };
        let clear_label = if state.rules.column_clear_enabled {
            "On"
        } else {
            "Off"
        };
        let rule_summary = match state.rules.end_mode {
            SkyjoEndMode::ScoreLimit => format!(
                "Score Limit: {} pts | Double Opener: {double_label} | Column Clear: {clear_label}",
                state.rules.target_score
            ),
            SkyjoEndMode::FixedRounds => format!(
                "Fixed Rounds: {} | Double Opener: {double_label} | Column Clear: {clear_label}",
                state.rules.fixed_rounds
            ),
        };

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
        let show_podium = matches!(state.phase, SkyjoPhase::RoundEnd | SkyjoPhase::GameOver);
        let stage_mode = if show_podium {
            platform_core::StageMode::RoundPodium
        } else if state.phase == SkyjoPhase::Playing {
            platform_core::StageMode::ActiveHeroGrid
        } else {
            platform_core::StageMode::TableRing
        };
        let min_hidden = state
            .grids
            .iter()
            .map(|g| {
                g.iter()
                    .filter(|s| matches!(s, GridSlot::Hidden(_)))
                    .count()
            })
            .min()
            .unwrap_or(12);
        let tension_level = if state.opener_idx.is_some() {
            90
        } else if min_hidden <= 2 {
            78
        } else if min_hidden <= 4 {
            52
        } else {
            22
        };
        TableSceneSpec {
            game_id: GAME_ID.to_owned(),
            game_title: "SKYJO".to_owned(),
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
            can_next_round: state.phase == SkyjoPhase::RoundEnd,
            match_over: state.phase == SkyjoPhase::GameOver,
            rule_summary,
            current_player_id: current_player_id.clone(),
            next_player_id,
            turn_direction: platform_core::TurnDirection::Clockwise,
            stage_mode,
            tension_level,
            focus_player_id: current_player_id,
            prompt_title: state.opener_idx.map(|_| "FINAL ROUND".to_owned()),
            prompt_detail: state
                .opener_idx
                .map(|_| format!("{} turn(s) remaining", state.final_turns_left)),
            show_direction_ring: false,
            ..TableSceneSpec::default()
        }
    }

    fn is_match_over(&self, state: &Self::State) -> bool {
        state.phase == SkyjoPhase::GameOver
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

fn deal_round(player_count: usize, seed: u64) -> (Vec<i8>, Vec<Vec<GridSlot>>) {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut deck = build_standard_deck();
    deck.shuffle(&mut rng);

    let mut grids = vec![Vec::with_capacity(GRID_SIZE); player_count];
    for _ in 0..GRID_SIZE {
        for grid in &mut grids {
            let value = deck
                .pop()
                .expect("150-card Skyjo deck holds 12 cards for up to 8 players");
            grid.push(GridSlot::Hidden(value));
        }
    }

    (deck, grids)
}

fn build_player_table_views(state: &SkyjoState) -> Vec<PlayerTableView> {
    state
        .players
        .iter()
        .enumerate()
        .map(|(idx, player)| {
            let mut visible_sum = 0i32;
            let mut hidden_count = 0u8;
            let cards = state.grids[idx]
                .iter()
                .map(|slot| match *slot {
                    GridSlot::Hidden(_) => {
                        hidden_count = hidden_count.saturating_add(1);
                        // Strictly strip face-down card values from every projection.
                        VisibleGridSlot {
                            face_up: false,
                            cleared: false,
                            value: None,
                        }
                    }
                    GridSlot::FaceUp(v) => {
                        visible_sum += i32::from(v);
                        VisibleGridSlot {
                            face_up: true,
                            cleared: false,
                            value: Some(v),
                        }
                    }
                    GridSlot::Cleared => VisibleGridSlot {
                        face_up: false,
                        cleared: true,
                        value: None,
                    },
                })
                .collect();

            PlayerTableView {
                id: player.id.clone(),
                name: player.name.clone(),
                avatar: player.avatar,
                is_bot: player.is_bot,
                cards,
                visible_sum,
                hidden_count,
                cleared_columns: state.columns_cleared_this_round[idx],
                total_score: state.total_scores[idx],
                last_round_score: state.last_round_scores[idx],
                is_opener: state.opener_idx == Some(idx),
                initial_revealed_count: state.initial_revealed_count[idx],
                initial_ready: state.initial_revealed_count[idx] >= 2,
            }
        })
        .collect()
}

fn player_index(state: &SkyjoState, player_id: &PlayerId) -> Option<usize> {
    state.players.iter().position(|p| &p.id == player_id)
}

fn apply_initial_reveal_action(
    state: &mut SkyjoState,
    player_id: &PlayerId,
    action: SkyjoAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    let idx = player_index(state, player_id)
        .ok_or_else(|| GameActionError::InvalidTarget("unknown player seat".into()))?;

    let SkyjoAction::RevealInitial { slot_index } = action else {
        return Err(GameActionError::InvalidPhase(
            "only reveal_initial is allowed during initial_reveal".into(),
        ));
    };

    if state.initial_revealed_count[idx] >= 2 {
        return Err(GameActionError::RuleViolation(
            "already revealed 2 initial cards".into(),
        ));
    }
    if slot_index >= state.grids[idx].len() {
        return Err(GameActionError::InvalidTarget(format!(
            "slot index {slot_index} out of bounds"
        )));
    }
    let GridSlot::Hidden(value) = state.grids[idx][slot_index] else {
        return Err(GameActionError::InvalidTarget(
            "slot is already face-up or cleared".into(),
        ));
    };

    state.grids[idx][slot_index] = GridSlot::FaceUp(value);
    state.initial_revealed_count[idx] = state.initial_revealed_count[idx].saturating_add(1);
    let name = state.players[idx].name.clone();
    let mut events = vec![GameEvent::public(
        format!("{name} flipped {value} face-up (slot #{}).", slot_index + 1),
        SfxCue::CardFlip,
    )];

    if state.initial_revealed_count.iter().all(|&c| c >= 2) {
        // Highest sum of the 2 revealed cards goes first; ties break to lowest seat index.
        let mut starter_idx = 0usize;
        let mut best_sum = i32::MIN;
        for (p_idx, grid) in state.grids.iter().enumerate() {
            let sum: i32 = grid
                .iter()
                .filter_map(|slot| slot.face_up_value().map(i32::from))
                .sum();
            if sum > best_sum {
                best_sum = sum;
                starter_idx = p_idx;
            }
        }

        let starter_card = state
            .deck
            .pop()
            .expect("150-card Skyjo deck leaves cards for initial discard");
        state.discard.push(starter_card);
        state.active_player_idx = starter_idx;
        state.turn_stage = TurnStage::ChooseAction;
        state.phase = SkyjoPhase::Playing;

        let starter_name = state.players[starter_idx].name.clone();
        events.push(GameEvent::public(
            format!(
                "All players flipped 2 cards! {starter_name} goes first (sum {best_sum}). Discard starts with {starter_card}."
            ),
            SfxCue::CardDeal,
        ));
    }

    Ok(events)
}

fn apply_playing_action(
    state: &mut SkyjoState,
    player_id: &PlayerId,
    action: SkyjoAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    let active_idx = state.active_player_idx;
    if &state.players[active_idx].id != player_id {
        return Err(GameActionError::NotYourTurn);
    }

    match (state.turn_stage, action) {
        (TurnStage::ChooseAction, SkyjoAction::DrawDeck) => {
            let mut events = Vec::new();
            if let Some(ev) = ensure_draw_deck(state) {
                events.push(ev);
            }
            let card = state.deck.pop().ok_or_else(|| {
                GameActionError::RuleViolation("draw deck has no cards available".into())
            })?;
            state.drawn_card = Some(card);
            state.drawn_from_discard = false;
            state.turn_stage = TurnStage::DecideDrawnCard;
            let name = state.players[active_idx].name.clone();
            events.push(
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
            );
            Ok(events)
        }
        (TurnStage::ChooseAction, SkyjoAction::TakeDiscard) => {
            let card = state
                .discard
                .pop()
                .ok_or_else(|| GameActionError::RuleViolation("discard pile is empty".into()))?;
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
                    card_key: card_key(card),
                    face_up: true,
                    count: 1,
                }),
            ])
        }
        (TurnStage::DecideDrawnCard, SkyjoAction::SwapGrid { slot_index }) => {
            apply_swap_grid(state, slot_index, false)
        }
        (TurnStage::PlaceDiscardCard, SkyjoAction::SwapGrid { slot_index }) => {
            apply_swap_grid(state, slot_index, true)
        }
        (TurnStage::DecideDrawnCard, SkyjoAction::DiscardAndFlip { slot_index }) => {
            apply_discard_and_flip(state, slot_index)
        }
        (stage, _) => Err(GameActionError::InvalidPhase(format!(
            "action not allowed during turn stage {stage:?}"
        ))),
    }
}

fn apply_swap_grid(
    state: &mut SkyjoState,
    slot_index: usize,
    from_discard: bool,
) -> Result<Vec<GameEvent>, GameActionError> {
    let active_idx = state.active_player_idx;
    if slot_index >= state.grids[active_idx].len() {
        return Err(GameActionError::InvalidTarget(format!(
            "slot index {slot_index} out of bounds"
        )));
    }
    if state.grids[active_idx][slot_index].is_cleared() {
        return Err(GameActionError::InvalidTarget(
            "cannot swap into a cleared slot".into(),
        ));
    }

    let drawn = state
        .drawn_card
        .take()
        .ok_or_else(|| GameActionError::InvalidPhase("no drawn card to place".into()))?;
    state.drawn_from_discard = false;

    let replaced = state.grids[active_idx][slot_index]
        .raw_value()
        .expect("checked non-cleared slot holds a card");
    state.grids[active_idx][slot_index] = GridSlot::FaceUp(drawn);
    state.discard.push(replaced);

    let name = state.players[active_idx].name.clone();
    let source = if from_discard {
        "the discard pile"
    } else {
        "the deck"
    };
    let active_id = state.players[active_idx].id.clone();
    let mut events = vec![
        GameEvent::public(
            format!(
                "{name} placed {drawn} from {source} into slot #{} and discarded {replaced}.",
                slot_index + 1
            ),
            SfxCue::CardSwap,
        )
        .with_animations(vec![
            platform_core::SceneAnimationHint::MoveCard {
                from: platform_core::SceneZone::Hand {
                    player_id: active_id.clone(),
                    slot: slot_index,
                },
                to: platform_core::SceneZone::Discard,
                card_key: card_key(replaced),
                face_up: true,
                count: 1,
            },
            platform_core::SceneAnimationHint::MoveCard {
                from: platform_core::SceneZone::Drawn,
                to: platform_core::SceneZone::Hand {
                    player_id: active_id,
                    slot: slot_index,
                },
                card_key: card_key(drawn),
                face_up: true,
                count: 1,
            },
        ]),
    ];

    if let Some(ev) = check_and_clear_column(state, active_idx, slot_index % GRID_COLS) {
        events.push(ev);
    }
    events.extend(finish_turn(state, active_idx));
    Ok(events)
}

fn apply_discard_and_flip(
    state: &mut SkyjoState,
    slot_index: usize,
) -> Result<Vec<GameEvent>, GameActionError> {
    let active_idx = state.active_player_idx;
    if slot_index >= state.grids[active_idx].len() {
        return Err(GameActionError::InvalidTarget(format!(
            "slot index {slot_index} out of bounds"
        )));
    }
    let GridSlot::Hidden(revealed) = state.grids[active_idx][slot_index] else {
        return Err(GameActionError::InvalidTarget(
            "must choose a face-down slot to flip".into(),
        ));
    };

    let drawn = state
        .drawn_card
        .take()
        .ok_or_else(|| GameActionError::InvalidPhase("no drawn card to discard".into()))?;
    state.drawn_from_discard = false;
    state.discard.push(drawn);
    state.grids[active_idx][slot_index] = GridSlot::FaceUp(revealed);

    let name = state.players[active_idx].name.clone();
    let active_id = state.players[active_idx].id.clone();
    let mut events = vec![
        GameEvent::public(
            format!(
                "{name} discarded {drawn} and flipped {revealed} (slot #{}).",
                slot_index + 1
            ),
            SfxCue::CardFlip,
        )
        .with_animations(vec![
            platform_core::SceneAnimationHint::MoveCard {
                from: platform_core::SceneZone::Drawn,
                to: platform_core::SceneZone::Discard,
                card_key: card_key(drawn),
                face_up: true,
                count: 1,
            },
            platform_core::SceneAnimationHint::FlipCard {
                zone: platform_core::SceneZone::Hand {
                    player_id: active_id,
                    slot: slot_index,
                },
                card_key: card_key(revealed),
                face_up: true,
            },
        ]),
    ];

    if let Some(ev) = check_and_clear_column(state, active_idx, slot_index % GRID_COLS) {
        events.push(ev);
    }
    events.extend(finish_turn(state, active_idx));
    Ok(events)
}

fn check_and_clear_column(
    state: &mut SkyjoState,
    player_idx: usize,
    col: usize,
) -> Option<GameEvent> {
    if !state.rules.column_clear_enabled || col >= GRID_COLS {
        return None;
    }
    let indices = [col, col + GRID_COLS, col + GRID_COLS * 2];
    let v0 = state.grids[player_idx][indices[0]].face_up_value()?;
    let v1 = state.grids[player_idx][indices[1]].face_up_value()?;
    let v2 = state.grids[player_idx][indices[2]].face_up_value()?;
    if v0 != v1 || v1 != v2 {
        return None;
    }

    for idx in indices {
        state.grids[player_idx][idx] = GridSlot::Cleared;
        state.discard.push(v0);
    }
    state.columns_cleared_this_round[player_idx] =
        state.columns_cleared_this_round[player_idx].saturating_add(1);

    let name = &state.players[player_idx].name;
    Some(GameEvent::public(
        format!("{name} cleared column {} of three {v0}s!", col + 1),
        SfxCue::ColumnClear,
    ))
}

fn ensure_draw_deck(state: &mut SkyjoState) -> Option<GameEvent> {
    if !state.deck.is_empty() || state.discard.len() <= 1 {
        return None;
    }
    let top = state.discard.pop()?;
    let mut recycled = std::mem::take(&mut state.discard);
    state.discard.push(top);

    let seed = state
        .round_seed
        .wrapping_add(state.reshuffle_count.wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add(0xD1B5_4A32_D192_ED03);
    state.reshuffle_count = state.reshuffle_count.saturating_add(1);

    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    recycled.shuffle(&mut rng);
    state.deck = recycled;

    Some(GameEvent::public(
        "Discard pile reshuffled into draw deck.",
        SfxCue::CardDeal,
    ))
}

fn finish_turn(state: &mut SkyjoState, finished_idx: usize) -> Vec<GameEvent> {
    let mut events = Vec::new();
    state.turns_completed = state.turns_completed.saturating_add(1);
    state.turn_stage = TurnStage::ChooseAction;
    state.drawn_card = None;
    state.drawn_from_discard = false;

    if state.opener_idx.is_none() {
        let all_revealed = state.grids[finished_idx].iter().all(|s| !s.is_hidden());
        if all_revealed {
            state.opener_idx = Some(finished_idx);
            state.final_turns_left = state.players.len().saturating_sub(1);
            let name = &state.players[finished_idx].name;
            events.push(GameEvent::public(
                format!("{name} revealed their entire grid! Everyone else gets 1 final turn."),
                SfxCue::CardFlip,
            ));
            if state.final_turns_left == 0 {
                events.extend(end_round(state));
                return events;
            }
        }
    } else {
        state.final_turns_left = state.final_turns_left.saturating_sub(1);
        if state.final_turns_left == 0 {
            events.extend(end_round(state));
            return events;
        }
    }

    if let Some(ev) = ensure_draw_deck(state) {
        events.push(ev);
    }
    state.active_player_idx = (state.active_player_idx + 1) % state.players.len();
    events
}

fn end_round(state: &mut SkyjoState) -> Vec<GameEvent> {
    let mut events = Vec::new();

    // Flip every remaining face-down card face-up.
    for grid in &mut state.grids {
        for slot in grid {
            if let GridSlot::Hidden(v) = *slot {
                *slot = GridSlot::FaceUp(v);
            }
        }
    }

    // Perform a final pass for any newly exposed matching columns.
    if state.rules.column_clear_enabled {
        for p_idx in 0..state.players.len() {
            for col in 0..GRID_COLS {
                if let Some(ev) = check_and_clear_column(state, p_idx, col) {
                    events.push(ev);
                }
            }
        }
    }

    let count = state.players.len();
    let raw_sums: Vec<i32> = state
        .grids
        .iter()
        .map(|g| g.iter().filter_map(|s| s.raw_value().map(i32::from)).sum())
        .collect();

    let mut opener_doubled = false;
    let mut round_deltas = raw_sums.clone();

    if state.rules.double_opener_penalty
        && let Some(o_idx) = state.opener_idx
    {
        let opener_raw = raw_sums[o_idx];
        let strictly_lowest = raw_sums
            .iter()
            .enumerate()
            .all(|(i, &s)| i == o_idx || opener_raw < s);
        if opener_raw > 0 && !strictly_lowest {
            round_deltas[o_idx] = opener_raw.saturating_mul(2);
            opener_doubled = true;
            let name = &state.players[o_idx].name;
            events.push(GameEvent::public(
                format!(
                    "{name} did not hold the strictly lowest score — round score doubled from {opener_raw} to {}!",
                    round_deltas[o_idx]
                ),
                SfxCue::Penalty,
            ));
        }
    }

    let min_delta = round_deltas.iter().copied().min().unwrap_or(0);
    let mut player_results = Vec::with_capacity(count);
    for (idx, player) in state.players.iter().enumerate() {
        let delta = round_deltas[idx];
        state.last_round_scores[idx] = delta;
        let new_total = state.total_scores[idx].saturating_add(delta);
        state.total_scores[idx] = new_total;

        player_results.push(PlayerRoundResult {
            player_id: player.id.clone(),
            name: player.name.clone(),
            cards: state.grids[idx].iter().map(|s| s.raw_value()).collect(),
            columns_cleared: state.columns_cleared_this_round[idx],
            raw_sum: raw_sums[idx],
            doubled: opener_doubled && state.opener_idx == Some(idx),
            round_delta: delta,
            new_total,
            is_winner: delta == min_delta,
        });
    }

    state.last_round_summary = Some(RoundSummary {
        round_number: state.round_number,
        opener_id: state.opener_idx.map(|i| state.players[i].id.clone()),
        opener_doubled,
        player_results,
    });

    let game_over = match state.rules.end_mode {
        SkyjoEndMode::ScoreLimit => state
            .total_scores
            .iter()
            .any(|&score| score >= i32::from(state.rules.target_score)),
        SkyjoEndMode::FixedRounds => state.round_number >= u16::from(state.rules.fixed_rounds),
    };

    if game_over {
        state.phase = SkyjoPhase::GameOver;
        let min_total = state.total_scores.iter().copied().min().unwrap_or(0);
        state.winner_ids = state
            .players
            .iter()
            .enumerate()
            .filter(|(i, _)| state.total_scores[*i] == min_total)
            .map(|(_, p)| p.id.clone())
            .collect();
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
        state.phase = SkyjoPhase::RoundEnd;
        events.push(GameEvent::public(
            format!("Round {} complete! Scores are in.", state.round_number),
            SfxCue::RoundEnd,
        ));
    }

    events
}

fn skyjo_scene_card(value: i8, owner_id: Option<PlayerId>) -> SceneCard {
    let sublabel = match value {
        -2 | -1 => Some("BONUS".to_owned()),
        0 => Some("ZERO".to_owned()),
        _ => None,
    };
    SceneCard::face_up(
        card_key(value),
        value.to_string(),
        sublabel,
        card_accent_hex(value),
        owner_id,
    )
}

fn cleared_scene_card(owner_id: Option<PlayerId>) -> SceneCard {
    SceneCard {
        card_key: "cleared".to_owned(),
        face_up: true,
        label: String::new(),
        sublabel: Some("CLEARED".to_owned()),
        accent_hex: "#1f2937".to_owned(),
        secondary_accent_hex: None,
        owner_id,
        is_selected: false,
        is_highlighted: false,
        slot_index: None,
    }
}
