use crate::bot::bot_decide;
use crate::rules::{GAME_ID, UnoRules, UnoScoringMode, built_in_presets, rule_schema};
use crate::types::{
    UnoAction, UnoCard, UnoCardKind, UnoCardView, UnoColor, UnoDirection, UnoPhase,
    UnoPlayerRoundResult, UnoPlayerView, UnoRoundSummary, UnoSeatView, UnoTvView, WILD_ACCENT_HEX,
};
use platform_core::{
    CardKeySpec, GameActionError, GameDescriptor, GameEvent, GameModule, PlayerId, PlayerInfo,
    RuleValue, SceneCard, SceneSeat, SceneStanding, SeatCardLayout, SfxCue, TableSceneSpec,
};
use rand::SeedableRng;
use rand::seq::SliceRandom;
use rand_chacha::ChaCha8Rng;
use std::collections::BTreeMap;

/// Minimum and maximum seats supported by UNO.
pub const MIN_PLAYERS: usize = 2;
pub const MAX_PLAYERS: usize = 8;

/// Number of cards dealt to each player at the start of every UNO hand.
pub const STARTING_HAND_SIZE: usize = 7;

/// Complete authoritative state for a UNO match.
#[derive(Debug, Clone)]
pub struct UnoState {
    pub rules: UnoRules,
    pub players: Vec<PlayerInfo>,
    pub phase: UnoPhase,
    pub round_number: u16,
    pub dealer_idx: usize,
    pub active_player_idx: usize,
    pub direction: UnoDirection,
    pub deck: Vec<UnoCard>,
    pub discard: Vec<UnoCard>,
    pub hands: Vec<Vec<UnoCard>>,
    pub active_color: Option<UnoColor>,
    pub pending_draw: usize,
    pub pending_draw_kind: Option<UnoCardKind>,
    pub drawn_card_index: Option<usize>,
    pub uno_called_badge: Vec<bool>,
    pub uno_precalled: Vec<bool>,
    pub uno_vulnerable: Vec<bool>,
    pub total_scores: Vec<u32>,
    pub last_round_deltas: Vec<u32>,
    pub last_round_summary: Option<UnoRoundSummary>,
    pub winner_ids: Vec<PlayerId>,
    pub match_seed: u64,
    pub reshuffle_count: u64,
    pub consecutive_empty_passes: usize,
}

/// Builds the official 108-card UNO deck:
/// 4 colors (`red`, `yellow`, `green`, `blue`), each with one `0`, two each of `1..=9`,
/// `skip`, `reverse`, `draw2`; plus 4 `wild` and 4 `wild_draw4`.
pub fn build_standard_deck() -> Vec<UnoCard> {
    let mut deck = Vec::with_capacity(108);
    for color in UnoColor::ALL {
        deck.push(UnoCard::new_colored(color, UnoCardKind::Number(0)));
        for n in 1..=9u8 {
            deck.push(UnoCard::new_colored(color, UnoCardKind::Number(n)));
            deck.push(UnoCard::new_colored(color, UnoCardKind::Number(n)));
        }
        for _ in 0..2 {
            deck.push(UnoCard::new_colored(color, UnoCardKind::Skip));
            deck.push(UnoCard::new_colored(color, UnoCardKind::Reverse));
            deck.push(UnoCard::new_colored(color, UnoCardKind::DrawTwo));
        }
    }
    for _ in 0..4 {
        deck.push(UnoCard::wild());
        deck.push(UnoCard::wild_draw_four());
    }
    debug_assert_eq!(deck.len(), 108);
    deck
}

/// Builds the 55 unique moddable card keys for UNO (`back`, 52 colored cards, `wild`, `wild_draw4`).
pub fn build_card_keys() -> Vec<CardKeySpec> {
    let mut keys = Vec::with_capacity(55);
    keys.push(CardKeySpec::new("back", "Card Back", "Back"));
    for color in UnoColor::ALL {
        let color_name = color.display_name();
        let color_key = color.as_str();
        for n in 0..=9u8 {
            keys.push(CardKeySpec::new(
                format!("{color_key}_{n}"),
                format!("{color_name} {n}"),
                color_name,
            ));
        }
        keys.push(CardKeySpec::new(
            format!("{color_key}_skip"),
            format!("{color_name} Skip"),
            "Action",
        ));
        keys.push(CardKeySpec::new(
            format!("{color_key}_reverse"),
            format!("{color_name} Reverse"),
            "Action",
        ));
        keys.push(CardKeySpec::new(
            format!("{color_key}_draw2"),
            format!("{color_name} Draw 2"),
            "Action",
        ));
    }
    keys.push(CardKeySpec::new("wild", "Wild", "Wild"));
    keys.push(CardKeySpec::new("wild_draw4", "Wild Draw 4", "Wild"));
    debug_assert_eq!(keys.len(), 55);
    keys
}

/// Unit plugin implementing [`GameModule`] for UNO.
#[derive(Debug, Default, Clone, Copy)]
pub struct UnoGame;

impl GameModule for UnoGame {
    type State = UnoState;
    type Action = UnoAction;
    type PlayerView = UnoPlayerView;
    type TvView = UnoTvView;

    fn descriptor(&self) -> GameDescriptor {
        GameDescriptor {
            id: GAME_ID.into(),
            name: "UNO".into(),
            tagline: "Match colors, stack action cards, swap hands, and shout UNO!".into(),
            min_players: MIN_PLAYERS,
            max_players: MAX_PLAYERS,
            rule_schema: rule_schema(),
            default_rules: UnoRules::default().to_map(),
            built_in_presets: built_in_presets(),
            card_keys: build_card_keys(),
        }
    }

    fn validate_rules(&self, rules: &BTreeMap<String, RuleValue>) -> Result<(), String> {
        UnoRules::from_map(rules).map(|_| ())
    }

    fn new_match(
        &self,
        players: &[PlayerInfo],
        rules: &BTreeMap<String, RuleValue>,
        seed: u64,
    ) -> Result<Self::State, String> {
        if players.len() < MIN_PLAYERS || players.len() > MAX_PLAYERS {
            return Err(format!(
                "UNO requires {MIN_PLAYERS}..={MAX_PLAYERS} players, got {}",
                players.len()
            ));
        }
        let parsed_rules = UnoRules::from_map(rules)?;
        let count = players.len();
        let mut state = UnoState {
            rules: parsed_rules,
            players: players.to_vec(),
            phase: UnoPhase::Playing,
            round_number: 1,
            dealer_idx: 0,
            active_player_idx: 0,
            direction: UnoDirection::Clockwise,
            deck: Vec::new(),
            discard: Vec::new(),
            hands: vec![Vec::new(); count],
            active_color: None,
            pending_draw: 0,
            pending_draw_kind: None,
            drawn_card_index: None,
            uno_called_badge: vec![false; count],
            uno_precalled: vec![false; count],
            uno_vulnerable: vec![false; count],
            total_scores: vec![0; count],
            last_round_deltas: vec![0; count],
            last_round_summary: None,
            winner_ids: Vec::new(),
            match_seed: seed,
            reshuffle_count: 0,
            consecutive_empty_passes: 0,
        };
        deal_and_flip(&mut state, seed);
        Ok(state)
    }

    fn apply_action(
        &self,
        state: &mut Self::State,
        player_id: &PlayerId,
        action: Self::Action,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        match state.phase {
            UnoPhase::Playing => apply_playing_action(state, player_id, action),
            UnoPhase::RoundEnd => Err(GameActionError::InvalidPhase(
                "round has ended; start the next round".into(),
            )),
            UnoPhase::GameOver => Err(GameActionError::InvalidPhase(
                "match is already over".into(),
            )),
        }
    }

    fn start_next_round(
        &self,
        state: &mut Self::State,
        seed: u64,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        if state.phase != UnoPhase::RoundEnd {
            return Err(GameActionError::InvalidPhase(
                "can only start next round from round_end phase".into(),
            ));
        }

        let count = state.players.len();
        state.round_number = state.round_number.saturating_add(1);
        state.dealer_idx = (state.dealer_idx + 1) % count;
        state.match_seed = seed;
        state.reshuffle_count = 0;
        state.phase = UnoPhase::Playing;
        state.last_round_deltas = vec![0; count];
        deal_and_flip(state, seed);

        let top_name = state
            .discard
            .last()
            .map(|c| c.display_name())
            .unwrap_or_else(|| "a card".to_owned());
        let active_name = &state.players[state.active_player_idx].name;
        Ok(vec![GameEvent::public(
            format!(
                "Round {} begins! Starting card: {top_name}. {active_name} is up first.",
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
        let is_active_viewer = viewer_idx == Some(state.active_player_idx);

        let (
            viewer_hand,
            playable_indices,
            jump_in_indices,
            drawn_card_index,
            can_pass_after_draw,
            can_call_uno,
            catchable_player_ids,
        ) = if let Some(idx) = viewer_idx {
            let hand: Vec<UnoCardView> = state.hands[idx].iter().map(|c| c.to_view()).collect();
            let playable = if state.phase == UnoPhase::Playing && idx == state.active_player_idx {
                (0..state.hands[idx].len())
                    .filter(|&card_idx| can_play_card_at(state, idx, card_idx))
                    .collect()
            } else {
                Vec::new()
            };
            let jump_in = if state.phase == UnoPhase::Playing && idx != state.active_player_idx {
                (0..state.hands[idx].len())
                    .filter(|&card_idx| can_jump_in_at(state, idx, card_idx))
                    .collect()
            } else {
                Vec::new()
            };
            let drawn = if is_active_viewer {
                state.drawn_card_index
            } else {
                None
            };
            let can_pass = state.phase == UnoPhase::Playing && drawn.is_some();
            let call_uno = can_player_call_uno(state, idx);
            let catchable = if state.phase == UnoPhase::Playing && state.rules.uno_call_penalty {
                state
                    .players
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| {
                        i != idx && state.hands[i].len() == 1 && state.uno_vulnerable[i]
                    })
                    .map(|(_, p)| p.id.clone())
                    .collect()
            } else {
                Vec::new()
            };
            (
                hand, playable, jump_in, drawn, can_pass, call_uno, catchable,
            )
        } else {
            (
                Vec::new(),
                Vec::new(),
                Vec::new(),
                None,
                false,
                false,
                Vec::new(),
            )
        };

        UnoPlayerView {
            phase: state.phase,
            round_number: state.round_number,
            rules: state.rules.clone(),
            direction: state.direction,
            deck_count: state.deck.len(),
            discard_top: state.discard.last().map(|c| c.to_view()),
            discard_count: state.discard.len(),
            active_color: state.active_color,
            active_color_hex: active_color_hex(state.active_color).to_owned(),
            pending_draw: state.pending_draw,
            pending_draw_kind: state.pending_draw_kind,
            active_player_id: state.players[state.active_player_idx].id.clone(),
            drawn_card_index,
            can_pass_after_draw,
            viewer_id: viewer.cloned(),
            viewer_hand,
            playable_indices,
            jump_in_indices,
            can_call_uno,
            catchable_player_ids,
            players: build_seat_views(state),
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_for_tv(&self, state: &Self::State) -> Self::TvView {
        UnoTvView {
            phase: state.phase,
            round_number: state.round_number,
            rules: state.rules.clone(),
            direction: state.direction,
            deck_count: state.deck.len(),
            discard_top: state.discard.last().map(|c| c.to_view()),
            discard_count: state.discard.len(),
            active_color: state.active_color,
            active_color_hex: active_color_hex(state.active_color).to_owned(),
            pending_draw: state.pending_draw,
            pending_draw_kind: state.pending_draw_kind,
            active_player_id: state.players[state.active_player_idx].id.clone(),
            players: build_seat_views(state),
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_table_scene(&self, state: &Self::State) -> TableSceneSpec {
        let phase_label = match state.phase {
            UnoPhase::Playing => {
                if state.pending_draw > 0 {
                    format!("+{} DRAW STACK", state.pending_draw)
                } else {
                    state.direction.label().to_owned()
                }
            }
            UnoPhase::RoundEnd => "ROUND END".to_owned(),
            UnoPhase::GameOver => "GAME OVER".to_owned(),
        };

        let top_card = state.discard.last().copied();
        let (banner_text, banner_accent_hex) = if state.phase == UnoPhase::Playing {
            let dir = state.direction.arrow_label();
            if state.pending_draw > 0 {
                (
                    Some(format!("+{} STACK! · {dir}", state.pending_draw)),
                    Some("#ff4757".to_owned()),
                )
            } else if let Some(top) = top_card
                && top.kind.is_wild()
                && let Some(color) = state.active_color
            {
                (
                    Some(format!(
                        "COLOR: {} · {dir}",
                        color.display_name().to_uppercase()
                    )),
                    Some(color.accent_hex().to_owned()),
                )
            } else {
                (
                    Some(dir.to_owned()),
                    Some(active_color_hex(state.active_color).to_owned()),
                )
            }
        } else {
            (None, None)
        };

        let discard_top = top_card.map(|c| uno_scene_card(c, None));

        // Surface chosen color explicitly in center_cards whenever the top discard is a Wild card.
        let mut center_cards = Vec::new();
        if let Some(top) = top_card
            && top.kind.is_wild()
            && let Some(color) = state.active_color
        {
            center_cards.push(SceneCard::face_up(
                format!("color_{}", color.as_str()),
                color.display_name().to_uppercase(),
                Some("ACTIVE COLOR".to_owned()),
                color.accent_hex(),
                None,
            ));
        }

        let show_podium = matches!(state.phase, UnoPhase::RoundEnd | UnoPhase::GameOver);
        let seats: Vec<platform_core::SceneSeat> = state
            .players
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let hand = &state.hands[idx];
                let count = hand.len();
                let is_active = state.phase == UnoPhase::Playing && idx == state.active_player_idx;
                let catchable =
                    state.rules.uno_call_penalty && count == 1 && state.uno_vulnerable[idx];
                let called_uno = count == 1 && state.uno_called_badge[idx];

                let cards = if show_podium {
                    hand.iter()
                        .take(10)
                        .map(|&c| uno_scene_card(c, Some(p.id.clone())))
                        .collect()
                } else {
                    (0..count.min(10))
                        .map(|_| SceneCard::face_down(Some(p.id.clone())))
                        .collect()
                };

                let status_badge = if catchable {
                    Some("CATCH UNO!".to_owned())
                } else if called_uno {
                    Some("UNO!".to_owned())
                } else if show_podium && count == 0 {
                    Some("OUT!".to_owned())
                } else {
                    None
                };

                let score_label = match state.rules.scoring_mode {
                    UnoScoringMode::SingleHand => {
                        if show_podium {
                            format!("{} pts", state.total_scores[idx])
                        } else {
                            format!("{} card{}", count, if count == 1 { "" } else { "s" })
                        }
                    }
                    UnoScoringMode::TargetScore => {
                        format!("{count} left · {} pts", state.total_scores[idx])
                    }
                };

                SceneSeat {
                    player_id: p.id.clone(),
                    name: p.name.clone(),
                    avatar: p.avatar,
                    is_bot: p.is_bot,
                    connected: p.connected,
                    is_active,
                    is_highlighted: catchable || called_uno,
                    status_badge,
                    score_label,
                    layout: SeatCardLayout::Fan,
                    cards,
                }
            })
            .collect();

        let mut standings: Vec<SceneStanding> = if let Some(summary) = &state.last_round_summary {
            summary
                .player_results
                .iter()
                .map(|r| {
                    let avatar = state
                        .players
                        .iter()
                        .find(|p| p.id == r.player_id)
                        .map(|p| p.avatar)
                        .unwrap_or_default();
                    let badge = if state.winner_ids.contains(&r.player_id) {
                        "WINNER".to_owned()
                    } else if r.is_winner {
                        "ROUND WIN".to_owned()
                    } else {
                        format!("{} left", r.remaining_cards.len())
                    };
                    SceneStanding {
                        player_id: r.player_id.clone(),
                        name: r.name.clone(),
                        avatar,
                        score: r.new_total.min(i32::MAX as u32) as i32,
                        delta_label: format!("+{}", r.round_delta),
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
                    score: state.total_scores[idx].min(i32::MAX as u32) as i32,
                    delta_label: String::new(),
                    badge: format!("{} left", state.hands[idx].len()),
                    is_winner: state.winner_ids.contains(&p.id),
                })
                .collect()
        };
        standings.sort_by_key(|s| std::cmp::Reverse(s.score));

        let mut house_flags = Vec::new();
        if state.rules.stack_draw_two {
            house_flags.push("Stack +2");
        }
        if state.rules.stack_draw_four {
            house_flags.push("Stack +4");
        }
        if state.rules.draw_until_playable {
            house_flags.push("Draw Until Play");
        }
        if state.rules.seven_zero_swap {
            house_flags.push("7-0 Swap");
        }
        if state.rules.jump_in {
            house_flags.push("Jump-In");
        }
        if state.rules.uno_call_penalty {
            house_flags.push("UNO Penalty");
        }
        let mode_label = match state.rules.scoring_mode {
            UnoScoringMode::SingleHand => "Single Hand".to_owned(),
            UnoScoringMode::TargetScore => format!("First to {} pts", state.rules.target_score),
        };
        let rule_summary = if house_flags.is_empty() {
            mode_label
        } else {
            format!("{mode_label} | {}", house_flags.join(" · "))
        };

        let turn_direction = match state.direction {
            UnoDirection::Clockwise => platform_core::TurnDirection::Clockwise,
            UnoDirection::CounterClockwise => platform_core::TurnDirection::CounterClockwise,
        };
        let current_player_id = seats
            .iter()
            .find(|s| s.is_active)
            .map(|s| s.player_id.clone());
        let next_player_id = current_player_id.as_ref().and_then(|curr| {
            let idx = seats.iter().position(|s| &s.player_id == curr)?;
            if seats.len() < 2 {
                return None;
            }
            let next_idx = match turn_direction {
                platform_core::TurnDirection::Clockwise => (idx + 1) % seats.len(),
                platform_core::TurnDirection::CounterClockwise => {
                    (idx + seats.len() - 1) % seats.len()
                }
            };
            Some(seats[next_idx].player_id.clone())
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
        let discard_top = discard_top.map(|c| c.with_highlighted(true));

        let any_uno = state.hands.iter().any(|h| h.len() == 1);
        let stage_mode = if show_podium {
            platform_core::StageMode::RoundPodium
        } else if state.pending_draw > 0 {
            platform_core::StageMode::DuelFocus
        } else {
            platform_core::StageMode::TableRing
        };
        let tension_level = if state.pending_draw >= 6 {
            95
        } else if state.pending_draw >= 4 {
            78
        } else if any_uno {
            84
        } else if state.pending_draw >= 2 {
            62
        } else {
            24
        };
        TableSceneSpec {
            game_id: GAME_ID.to_owned(),
            game_title: "UNO".to_owned(),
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
            can_next_round: state.phase == UnoPhase::RoundEnd,
            match_over: state.phase == UnoPhase::GameOver,
            rule_summary,
            current_player_id: current_player_id.clone(),
            next_player_id,
            turn_direction,
            stage_mode,
            tension_level,
            focus_player_id: current_player_id,
            prompt_title: if state.pending_draw > 0 {
                Some(format!("+{} STACK", state.pending_draw))
            } else if any_uno {
                Some("UNO ALERT".to_owned())
            } else {
                None
            },
            show_direction_ring: true,
            ..TableSceneSpec::default()
        }
    }

    fn is_match_over(&self, state: &Self::State) -> bool {
        state.phase == UnoPhase::GameOver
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

fn deal_and_flip(state: &mut UnoState, seed: u64) {
    let count = state.players.len();
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut deck = build_standard_deck();
    deck.shuffle(&mut rng);

    let mut hands = vec![Vec::with_capacity(STARTING_HAND_SIZE); count];
    for _ in 0..STARTING_HAND_SIZE {
        for hand in &mut hands {
            let card = deck
                .pop()
                .expect("108-card deck holds 7 cards for up to 8 players");
            hand.push(card);
        }
    }

    // Re-insert any opening Wild Draw Four back into the deck and reshuffle until another card appears.
    let first_card = loop {
        let candidate = deck
            .pop()
            .expect("108-card deck leaves plenty of cards after deal");
        if candidate.kind == UnoCardKind::WildDrawFour {
            deck.push(candidate);
            deck.shuffle(&mut rng);
        } else {
            break candidate;
        }
    };

    state.deck = deck;
    state.discard = vec![first_card];
    state.hands = hands;
    state.direction = UnoDirection::Clockwise;
    state.active_color = first_card.color;
    state.pending_draw = 0;
    state.pending_draw_kind = None;
    state.drawn_card_index = None;
    state.uno_called_badge = vec![false; count];
    state.uno_precalled = vec![false; count];
    state.uno_vulnerable = vec![false; count];
    state.consecutive_empty_passes = 0;

    let left_of_dealer = (state.dealer_idx + 1) % count;
    match first_card.kind {
        UnoCardKind::Skip => {
            state.active_player_idx = next_idx(left_of_dealer, state.direction, count);
        }
        UnoCardKind::Reverse => {
            state.direction = UnoDirection::CounterClockwise;
            // Official rule (and 2-player Skip equivalence): dealer goes first.
            state.active_player_idx = state.dealer_idx;
        }
        UnoCardKind::DrawTwo => {
            if state.rules.stack_draw_two || state.rules.stack_draw_four {
                state.pending_draw = 2;
                state.pending_draw_kind = Some(UnoCardKind::DrawTwo);
                state.active_player_idx = left_of_dealer;
            } else {
                for _ in 0..2 {
                    if let Some(c) = draw_one_card(state) {
                        state.hands[left_of_dealer].push(c);
                    }
                }
                state.active_player_idx = next_idx(left_of_dealer, state.direction, count);
            }
        }
        UnoCardKind::Wild => {
            // Opening Wild leaves active_color unset so the first player may play any card.
            state.active_color = None;
            state.active_player_idx = left_of_dealer;
        }
        UnoCardKind::Number(_) => {
            state.active_player_idx = left_of_dealer;
        }
        UnoCardKind::WildDrawFour => unreachable!("WD4 opening card is reshuffled"),
    }
}

fn apply_playing_action(
    state: &mut UnoState,
    player_id: &PlayerId,
    action: UnoAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    let actor_idx = player_index(state, player_id)
        .ok_or_else(|| GameActionError::InvalidTarget("unknown player seat".into()))?;

    match action {
        UnoAction::CallUno => apply_call_uno(state, actor_idx),
        UnoAction::CatchUno { target_player } => apply_catch_uno(state, actor_idx, &target_player),
        UnoAction::JumpIn { card_index } => apply_jump_in(state, actor_idx, card_index),
        UnoAction::PlayCard {
            card_index,
            chosen_color,
            swap_target,
            call_uno,
        } => {
            if actor_idx != state.active_player_idx {
                return Err(GameActionError::NotYourTurn);
            }
            apply_play_card(
                state,
                actor_idx,
                card_index,
                chosen_color,
                swap_target,
                call_uno,
            )
        }
        UnoAction::DrawCard => {
            if actor_idx != state.active_player_idx {
                return Err(GameActionError::NotYourTurn);
            }
            apply_draw_card(state, actor_idx)
        }
        UnoAction::PassAfterDraw => {
            if actor_idx != state.active_player_idx {
                return Err(GameActionError::NotYourTurn);
            }
            apply_pass_after_draw(state, actor_idx)
        }
    }
}

fn apply_call_uno(
    state: &mut UnoState,
    actor_idx: usize,
) -> Result<Vec<GameEvent>, GameActionError> {
    let hand_len = state.hands[actor_idx].len();
    let name = state.players[actor_idx].name.clone();
    match hand_len {
        1 => {
            if state.uno_called_badge[actor_idx] && !state.uno_vulnerable[actor_idx] {
                return Err(GameActionError::RuleViolation("UNO already called".into()));
            }
            state.uno_vulnerable[actor_idx] = false;
            state.uno_precalled[actor_idx] = false;
            state.uno_called_badge[actor_idx] = true;
            Ok(vec![GameEvent::public(
                format!("{name} shouted UNO!"),
                SfxCue::UnoCalled,
            )])
        }
        2 => {
            if state.uno_precalled[actor_idx] {
                return Err(GameActionError::RuleViolation("UNO already called".into()));
            }
            state.uno_precalled[actor_idx] = true;
            Ok(vec![GameEvent::public(
                format!("{name} called UNO!"),
                SfxCue::UnoCalled,
            )])
        }
        _ => Err(GameActionError::RuleViolation(
            "can only call UNO while holding 1 or 2 cards".into(),
        )),
    }
}

fn apply_catch_uno(
    state: &mut UnoState,
    actor_idx: usize,
    target_player: &PlayerId,
) -> Result<Vec<GameEvent>, GameActionError> {
    if !state.rules.uno_call_penalty {
        return Err(GameActionError::RuleViolation(
            "UNO catch penalty is disabled by house rules".into(),
        ));
    }
    let target_idx = player_index(state, target_player)
        .ok_or_else(|| GameActionError::InvalidTarget("unknown target player".into()))?;
    if target_idx == actor_idx {
        return Err(GameActionError::InvalidTarget(
            "cannot catch yourself".into(),
        ));
    }
    if state.hands[target_idx].len() != 1 || !state.uno_vulnerable[target_idx] {
        return Err(GameActionError::RuleViolation(
            "target player is not catchable for UNO".into(),
        ));
    }

    let drawn = draw_multiple(state, target_idx, 2);
    state.uno_vulnerable[target_idx] = false;
    state.uno_precalled[target_idx] = false;
    state.uno_called_badge[target_idx] = false;

    let actor_name = &state.players[actor_idx].name;
    let target_name = &state.players[target_idx].name;
    Ok(vec![GameEvent::public(
        format!("{actor_name} caught {target_name} without calling UNO! (+{drawn} cards)"),
        SfxCue::Penalty,
    )])
}

fn apply_play_card(
    state: &mut UnoState,
    actor_idx: usize,
    card_index: usize,
    chosen_color: Option<UnoColor>,
    swap_target: Option<PlayerId>,
    call_uno: bool,
) -> Result<Vec<GameEvent>, GameActionError> {
    if card_index >= state.hands[actor_idx].len() {
        return Err(GameActionError::InvalidTarget(format!(
            "card index {card_index} out of bounds"
        )));
    }
    if let Some(drawn_idx) = state.drawn_card_index
        && card_index != drawn_idx
    {
        return Err(GameActionError::RuleViolation(
            "after drawing, you may only play the drawn card or pass".into(),
        ));
    }

    let card = state.hands[actor_idx][card_index];
    if !can_play_card_at(state, actor_idx, card_index) {
        return Err(if state.pending_draw > 0 {
            GameActionError::RuleViolation(
                "must stack a valid draw card or draw the pending penalty".into(),
            )
        } else {
            GameActionError::RuleViolation(format!(
                "{} cannot be played on the current card",
                card.display_name()
            ))
        });
    }

    let new_color = if card.kind.is_wild() {
        Some(chosen_color.ok_or_else(|| {
            GameActionError::InvalidPayload("wild card requires chosen_color".into())
        })?)
    } else {
        card.color
    };

    let will_have_cards_left = state.hands[actor_idx].len() > 1;
    let swap_target_idx = if state.rules.seven_zero_swap
        && card.kind == UnoCardKind::Number(7)
        && will_have_cards_left
    {
        let target_id = swap_target.ok_or_else(|| {
            GameActionError::InvalidTarget(
                "playing a 7 with 7-0 swap enabled requires a swap_target".into(),
            )
        })?;
        let target_idx = player_index(state, &target_id)
            .ok_or_else(|| GameActionError::InvalidTarget("unknown swap_target player".into()))?;
        if target_idx == actor_idx {
            return Err(GameActionError::InvalidTarget(
                "cannot swap hands with yourself".into(),
            ));
        }
        Some(target_idx)
    } else {
        None
    };

    let precalled = state.uno_precalled[actor_idx];
    state.uno_precalled[actor_idx] = false;
    state.drawn_card_index = None;
    state.consecutive_empty_passes = 0;

    let played = state.hands[actor_idx].remove(card_index);
    state.discard.push(played);
    state.active_color = new_color;

    let mut events = Vec::new();
    let actor_name = state.players[actor_idx].name.clone();
    let color_note = if played.kind.is_wild()
        && let Some(c) = new_color
    {
        format!(" and chose {}", c.display_name())
    } else {
        String::new()
    };
    let actor_id = state.players[actor_idx].id.clone();
    events.push(
        GameEvent::public(
            format!("{actor_name} played {}{color_note}.", played.display_name()),
            card_play_sfx(played.kind),
        )
        .with_animation(platform_core::SceneAnimationHint::MoveCard {
            from: platform_core::SceneZone::Hand {
                player_id: actor_id.clone(),
                slot: 0,
            },
            to: platform_core::SceneZone::Discard,
            card_key: played.card_key(),
            face_up: true,
            count: 1,
        }),
    );

    // Check immediate win before 7-0 hand swap/rotation so an empty hand never rotates away.
    if state.hands[actor_idx].is_empty() {
        events.extend(finish_round(state, actor_idx, false));
        return Ok(events);
    }

    // Apply 7-0 hand swaps/rotations if enabled.
    if state.rules.seven_zero_swap {
        match played.kind {
            UnoCardKind::Number(7) => {
                if let Some(target_idx) = swap_target_idx {
                    state.hands.swap(actor_idx, target_idx);
                    state.uno_vulnerable[target_idx] = false;
                    state.uno_precalled[target_idx] = false;
                    state.uno_called_badge[target_idx] = false;
                    let target_name = &state.players[target_idx].name;
                    let target_id = state.players[target_idx].id.clone();
                    events.push(
                        GameEvent::public(
                            format!("{actor_name} swapped hands with {target_name}!"),
                            SfxCue::CardSwap,
                        )
                        .with_animation(
                            platform_core::SceneAnimationHint::SwapCards {
                                a: platform_core::SceneZone::Hand {
                                    player_id: actor_id.clone(),
                                    slot: 0,
                                },
                                b: platform_core::SceneZone::Hand {
                                    player_id: target_id,
                                    slot: 0,
                                },
                            },
                        ),
                    );
                }
            }
            UnoCardKind::Number(0) => {
                rotate_hands(state);
                events.push(GameEvent::public(
                    format!("All hands rotated {}!", state.direction.label()),
                    SfxCue::CardSwap,
                ));
            }
            _ => {}
        }
    }

    // Update UNO state for actor after any swap/rotation.
    update_uno_state_after_play(state, actor_idx, call_uno || precalled, &mut events);

    // Resolve action card effects and advance turn pointer from actor_idx.
    resolve_card_effect_and_advance(state, actor_idx, played.kind, &mut events);
    Ok(events)
}

fn apply_jump_in(
    state: &mut UnoState,
    actor_idx: usize,
    card_index: usize,
) -> Result<Vec<GameEvent>, GameActionError> {
    if !state.rules.jump_in {
        return Err(GameActionError::RuleViolation(
            "jump-in rule is disabled".into(),
        ));
    }
    if actor_idx == state.active_player_idx {
        return Err(GameActionError::RuleViolation(
            "it is already your turn; use play_card".into(),
        ));
    }
    if state.pending_draw > 0 {
        return Err(GameActionError::RuleViolation(
            "cannot jump in during a pending draw penalty".into(),
        ));
    }
    if state.drawn_card_index.is_some() {
        return Err(GameActionError::RuleViolation(
            "cannot jump in after the active player has drawn a playable card".into(),
        ));
    }
    if card_index >= state.hands[actor_idx].len() {
        return Err(GameActionError::InvalidTarget(format!(
            "card index {card_index} out of bounds"
        )));
    }
    if !can_jump_in_at(state, actor_idx, card_index) {
        return Err(GameActionError::RuleViolation(
            "jump-in requires an exact same color and kind card".into(),
        ));
    }

    let precalled = state.uno_precalled[actor_idx];
    state.uno_precalled[actor_idx] = false;
    state.consecutive_empty_passes = 0;

    let played = state.hands[actor_idx].remove(card_index);
    state.discard.push(played);
    state.active_color = played.color;

    let actor_name = state.players[actor_idx].name.clone();
    let mut events = vec![GameEvent::public(
        format!("{actor_name} jumped in with {}!", played.display_name()),
        SfxCue::AbilityTrigger,
    )];

    if state.hands[actor_idx].is_empty() {
        events.extend(finish_round(state, actor_idx, false));
        return Ok(events);
    }

    // 0 rotates hands automatically on Jump-In; 7 has no swap_target field so skip swap cleanly.
    if state.rules.seven_zero_swap && played.kind == UnoCardKind::Number(0) {
        rotate_hands(state);
        events.push(GameEvent::public(
            format!("All hands rotated {}!", state.direction.label()),
            SfxCue::CardSwap,
        ));
    }

    update_uno_state_after_play(state, actor_idx, precalled, &mut events);
    resolve_card_effect_and_advance(state, actor_idx, played.kind, &mut events);
    Ok(events)
}

fn apply_draw_card(
    state: &mut UnoState,
    actor_idx: usize,
) -> Result<Vec<GameEvent>, GameActionError> {
    if state.drawn_card_index.is_some() {
        return Err(GameActionError::RuleViolation(
            "already drew a playable card; play it or pass".into(),
        ));
    }

    let count = state.players.len();
    let actor_name = state.players[actor_idx].name.clone();

    // Case 1: accept accumulated pending draw penalty (+2 / +4 stack).
    if state.pending_draw > 0 {
        let penalty = state.pending_draw;
        let drawn = draw_multiple(state, actor_idx, penalty);
        state.pending_draw = 0;
        state.pending_draw_kind = None;
        if drawn > 0 {
            clear_uno_flags(state, actor_idx);
        }
        state.active_player_idx = next_idx(actor_idx, state.direction, count);
        let next_name = &state.players[state.active_player_idx].name;
        let actor_id = state.players[actor_idx].id.clone();
        return Ok(vec![
            GameEvent::public(
                format!("{actor_name} drew {drawn} penalty card(s)! {next_name}'s turn."),
                SfxCue::DrawPenalty,
            )
            .with_animation(platform_core::SceneAnimationHint::MoveCard {
                from: platform_core::SceneZone::Deck,
                to: platform_core::SceneZone::Hand {
                    player_id: actor_id,
                    slot: 0,
                },
                card_key: "back".to_owned(),
                face_up: false,
                count: drawn.min(u8::MAX as usize) as u8,
            }),
        ]);
    }

    // Case 2: draw until playable house rule.
    if state.rules.draw_until_playable {
        let mut drawn_count = 0usize;
        let mut found_playable = false;
        while let Some(card) = draw_one_card(state) {
            state.hands[actor_idx].push(card);
            drawn_count += 1;
            let idx = state.hands[actor_idx].len() - 1;
            if is_playable_normal(state, card) {
                state.drawn_card_index = Some(idx);
                found_playable = true;
                break;
            }
        }
        if drawn_count > 0 {
            clear_uno_flags(state, actor_idx);
        }
        if found_playable {
            let actor_id = state.players[actor_idx].id.clone();
            return Ok(vec![
                GameEvent::public(
                    format!("{actor_name} drew {drawn_count} card(s) and found a playable card."),
                    SfxCue::CardFlip,
                )
                .with_animation(platform_core::SceneAnimationHint::MoveCard {
                    from: platform_core::SceneZone::Deck,
                    to: platform_core::SceneZone::Hand {
                        player_id: actor_id,
                        slot: 0,
                    },
                    card_key: "back".to_owned(),
                    face_up: false,
                    count: drawn_count.min(u8::MAX as usize) as u8,
                }),
            ]);
        }
        if drawn_count == 0 {
            return Ok(handle_empty_deck_pass(state, actor_idx));
        }
        state.active_player_idx = next_idx(actor_idx, state.direction, count);
        let next_name = &state.players[state.active_player_idx].name;
        return Ok(vec![GameEvent::public(
            format!("{actor_name} drew {drawn_count} card(s) (deck empty). {next_name}'s turn."),
            SfxCue::CardFlip,
        )]);
    }

    // Case 3: standard single draw.
    let Some(card) = draw_one_card(state) else {
        return Ok(handle_empty_deck_pass(state, actor_idx));
    };
    state.hands[actor_idx].push(card);
    clear_uno_flags(state, actor_idx);
    let idx = state.hands[actor_idx].len() - 1;
    if is_playable_normal(state, card) {
        state.drawn_card_index = Some(idx);
        let actor_id = state.players[actor_idx].id.clone();
        Ok(vec![
            GameEvent::public(format!("{actor_name} drew a card."), SfxCue::CardFlip)
                .with_animation(platform_core::SceneAnimationHint::MoveCard {
                    from: platform_core::SceneZone::Deck,
                    to: platform_core::SceneZone::Hand {
                        player_id: actor_id,
                        slot: 0,
                    },
                    card_key: "back".to_owned(),
                    face_up: false,
                    count: 1,
                }),
        ])
    } else {
        state.active_player_idx = next_idx(actor_idx, state.direction, count);
        let next_name = &state.players[state.active_player_idx].name;
        let actor_id = state.players[actor_idx].id.clone();
        Ok(vec![
            GameEvent::public(
                format!("{actor_name} drew a card. {next_name}'s turn."),
                SfxCue::CardFlip,
            )
            .with_animation(platform_core::SceneAnimationHint::MoveCard {
                from: platform_core::SceneZone::Deck,
                to: platform_core::SceneZone::Hand {
                    player_id: actor_id,
                    slot: 0,
                },
                card_key: "back".to_owned(),
                face_up: false,
                count: 1,
            }),
        ])
    }
}

fn apply_pass_after_draw(
    state: &mut UnoState,
    actor_idx: usize,
) -> Result<Vec<GameEvent>, GameActionError> {
    if state.drawn_card_index.is_none() {
        return Err(GameActionError::RuleViolation(
            "must draw a playable card before passing".into(),
        ));
    }
    state.drawn_card_index = None;
    let count = state.players.len();
    state.active_player_idx = next_idx(actor_idx, state.direction, count);
    let actor_name = &state.players[actor_idx].name;
    let next_name = &state.players[state.active_player_idx].name;
    Ok(vec![GameEvent::public(
        format!("{actor_name} kept the drawn card. {next_name}'s turn."),
        SfxCue::ButtonTap,
    )])
}

fn handle_empty_deck_pass(state: &mut UnoState, actor_idx: usize) -> Vec<GameEvent> {
    let count = state.players.len();
    let actor_name = state.players[actor_idx].name.clone();
    state.consecutive_empty_passes = state.consecutive_empty_passes.saturating_add(1);
    if state.consecutive_empty_passes >= count * 2 {
        let winner_idx = select_deadlock_winner(state);
        return finish_round(state, winner_idx, true);
    }
    state.active_player_idx = next_idx(actor_idx, state.direction, count);
    let next_name = &state.players[state.active_player_idx].name;
    vec![GameEvent::public(
        format!("Deck is empty; {actor_name} passes. {next_name}'s turn."),
        SfxCue::ButtonTap,
    )]
}

fn resolve_card_effect_and_advance(
    state: &mut UnoState,
    actor_idx: usize,
    kind: UnoCardKind,
    events: &mut Vec<GameEvent>,
) {
    let count = state.players.len();
    match kind {
        UnoCardKind::Skip => {
            let skipped = next_idx(actor_idx, state.direction, count);
            let skipped_name = &state.players[skipped].name;
            state.active_player_idx = next_idx(skipped, state.direction, count);
            events.push(GameEvent::public(
                format!("{skipped_name} was skipped!"),
                SfxCue::SkipReverse,
            ));
        }
        UnoCardKind::Reverse => {
            state.direction = state.direction.reversed();
            if count == 2 {
                // In 2-player UNO, Reverse acts like Skip so the actor plays again.
                state.active_player_idx = actor_idx;
            } else {
                state.active_player_idx = next_idx(actor_idx, state.direction, count);
            }
            events.push(GameEvent::public(
                format!("Direction reversed to {}!", state.direction.label()),
                SfxCue::SkipReverse,
            ));
        }
        UnoCardKind::DrawTwo => {
            let target = next_idx(actor_idx, state.direction, count);
            if state.rules.stack_draw_two || state.rules.stack_draw_four {
                state.pending_draw += 2;
                state.pending_draw_kind = Some(UnoCardKind::DrawTwo);
                state.active_player_idx = target;
                let target_name = &state.players[target].name;
                events.push(GameEvent::public(
                    format!("{target_name} faces a +{} stack!", state.pending_draw),
                    SfxCue::DrawPenalty,
                ));
            } else {
                let drawn = draw_multiple(state, target, 2);
                if drawn > 0 {
                    clear_uno_flags(state, target);
                }
                let target_name = state.players[target].name.clone();
                state.active_player_idx = next_idx(target, state.direction, count);
                events.push(GameEvent::public(
                    format!("{target_name} draws {drawn} and is skipped!"),
                    SfxCue::DrawPenalty,
                ));
            }
        }
        UnoCardKind::WildDrawFour => {
            let target = next_idx(actor_idx, state.direction, count);
            if state.rules.stack_draw_four {
                state.pending_draw += 4;
                state.pending_draw_kind = Some(UnoCardKind::WildDrawFour);
                state.active_player_idx = target;
                let target_name = &state.players[target].name;
                events.push(GameEvent::public(
                    format!("{target_name} faces a +{} stack!", state.pending_draw),
                    SfxCue::DrawPenalty,
                ));
            } else {
                let drawn = draw_multiple(state, target, 4);
                if drawn > 0 {
                    clear_uno_flags(state, target);
                }
                let target_name = state.players[target].name.clone();
                state.active_player_idx = next_idx(target, state.direction, count);
                events.push(GameEvent::public(
                    format!("{target_name} draws {drawn} and is skipped!"),
                    SfxCue::DrawPenalty,
                ));
            }
        }
        UnoCardKind::Number(_) | UnoCardKind::Wild => {
            state.active_player_idx = next_idx(actor_idx, state.direction, count);
        }
    }
}

fn rotate_hands(state: &mut UnoState) {
    let count = state.players.len();
    if count <= 1 {
        return;
    }
    match state.direction {
        UnoDirection::Clockwise => state.hands.rotate_right(1),
        UnoDirection::CounterClockwise => state.hands.rotate_left(1),
    }
    // Nobody who passively received a 1-card hand via rotation should be unfairly catchable.
    for i in 0..count {
        state.uno_vulnerable[i] = false;
        state.uno_precalled[i] = false;
        state.uno_called_badge[i] = false;
    }
}

fn update_uno_state_after_play(
    state: &mut UnoState,
    actor_idx: usize,
    called_uno: bool,
    events: &mut Vec<GameEvent>,
) {
    if state.hands[actor_idx].len() == 1 {
        if called_uno {
            state.uno_vulnerable[actor_idx] = false;
            state.uno_called_badge[actor_idx] = true;
            let name = &state.players[actor_idx].name;
            events.push(GameEvent::public(
                format!("{name} shouted UNO!"),
                SfxCue::UnoCalled,
            ));
        } else {
            state.uno_called_badge[actor_idx] = false;
            state.uno_vulnerable[actor_idx] = state.rules.uno_call_penalty;
        }
    } else {
        state.uno_vulnerable[actor_idx] = false;
        state.uno_called_badge[actor_idx] = false;
    }
}

fn clear_uno_flags(state: &mut UnoState, player_idx: usize) {
    state.uno_vulnerable[player_idx] = false;
    state.uno_precalled[player_idx] = false;
    state.uno_called_badge[player_idx] = false;
}

fn draw_multiple(state: &mut UnoState, target_idx: usize, amount: usize) -> usize {
    let mut drawn = 0;
    for _ in 0..amount {
        if let Some(card) = draw_one_card(state) {
            state.hands[target_idx].push(card);
            drawn += 1;
        } else {
            break;
        }
    }
    drawn
}

fn draw_one_card(state: &mut UnoState) -> Option<UnoCard> {
    if let Some(card) = state.deck.pop() {
        return Some(card);
    }
    if state.discard.len() <= 1 {
        return None;
    }
    let top = state.discard.pop().expect("discard has at least 2 cards");
    state.deck.append(&mut state.discard);
    state.discard.push(top);

    state.reshuffle_count = state.reshuffle_count.wrapping_add(1);
    let reshuffle_seed = state
        .match_seed
        .wrapping_add(state.reshuffle_count.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut rng = ChaCha8Rng::seed_from_u64(reshuffle_seed);
    state.deck.shuffle(&mut rng);
    state.deck.pop()
}

fn finish_round(state: &mut UnoState, winner_idx: usize, deck_deadlock: bool) -> Vec<GameEvent> {
    let count = state.players.len();
    let hand_points: Vec<u32> = state
        .hands
        .iter()
        .map(|h| h.iter().map(|c| u32::from(c.point_value())).sum())
        .collect();
    let points_awarded: u32 = hand_points
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != winner_idx)
        .map(|(_, &pts)| pts)
        .sum();

    state.total_scores[winner_idx] = state.total_scores[winner_idx].saturating_add(points_awarded);
    state.last_round_deltas = (0..count)
        .map(|i| if i == winner_idx { points_awarded } else { 0 })
        .collect();
    state.pending_draw = 0;
    state.pending_draw_kind = None;
    state.drawn_card_index = None;
    for i in 0..count {
        clear_uno_flags(state, i);
    }

    let player_results: Vec<UnoPlayerRoundResult> = state
        .players
        .iter()
        .enumerate()
        .map(|(i, p)| UnoPlayerRoundResult {
            player_id: p.id.clone(),
            name: p.name.clone(),
            remaining_cards: state.hands[i].iter().map(|c| c.to_view()).collect(),
            hand_points: hand_points[i],
            round_delta: state.last_round_deltas[i],
            new_total: state.total_scores[i],
            is_winner: i == winner_idx,
        })
        .collect();

    let winner_id = state.players[winner_idx].id.clone();
    let winner_name = state.players[winner_idx].name.clone();
    state.last_round_summary = Some(UnoRoundSummary {
        round_number: state.round_number,
        winner_id,
        points_awarded,
        deck_deadlock,
        player_results,
    });

    let match_over = match state.rules.scoring_mode {
        UnoScoringMode::SingleHand => true,
        UnoScoringMode::TargetScore => state.total_scores[winner_idx] >= state.rules.target_score,
    };

    let reason = if deck_deadlock {
        format!(
            "Deck deadlock! {winner_name} wins the hand with fewest cards (+{points_awarded} pts)."
        )
    } else {
        format!(
            "{winner_name} wins Round {} (+{points_awarded} pts)!",
            state.round_number
        )
    };

    if match_over {
        state.phase = UnoPhase::GameOver;
        let max_score = state.total_scores.iter().copied().max().unwrap_or(0);
        state.winner_ids = state
            .players
            .iter()
            .enumerate()
            .filter(|&(i, _)| state.total_scores[i] == max_score)
            .map(|(_, p)| p.id.clone())
            .collect();
        let champion_names: Vec<&str> = state
            .players
            .iter()
            .filter(|p| state.winner_ids.contains(&p.id))
            .map(|p| p.name.as_str())
            .collect();
        vec![
            GameEvent::public(reason, SfxCue::RoundEnd),
            GameEvent::public(
                format!("Match over! Winner: {}!", champion_names.join(" & ")),
                SfxCue::Victory,
            ),
        ]
    } else {
        state.phase = UnoPhase::RoundEnd;
        vec![GameEvent::public(reason, SfxCue::RoundEnd)]
    }
}

fn select_deadlock_winner(state: &UnoState) -> usize {
    (0..state.players.len())
        .min_by_key(|&i| {
            let pts: u32 = state.hands[i]
                .iter()
                .map(|c| u32::from(c.point_value()))
                .sum();
            (state.hands[i].len(), pts, i)
        })
        .unwrap_or(0)
}

fn can_play_card_at(state: &UnoState, player_idx: usize, card_index: usize) -> bool {
    if state.phase != UnoPhase::Playing || player_idx != state.active_player_idx {
        return false;
    }
    let Some(&card) = state.hands[player_idx].get(card_index) else {
        return false;
    };
    if let Some(drawn_idx) = state.drawn_card_index
        && card_index != drawn_idx
    {
        return false;
    }
    if state.pending_draw > 0 {
        return match state.pending_draw_kind {
            Some(UnoCardKind::DrawTwo) => {
                (state.rules.stack_draw_two && card.kind == UnoCardKind::DrawTwo)
                    || (state.rules.stack_draw_four && card.kind == UnoCardKind::WildDrawFour)
            }
            Some(UnoCardKind::WildDrawFour) => {
                state.rules.stack_draw_four && card.kind == UnoCardKind::WildDrawFour
            }
            _ => false,
        };
    }
    is_playable_normal(state, card)
}

fn is_playable_normal(state: &UnoState, card: UnoCard) -> bool {
    if card.kind.is_wild() {
        return true;
    }
    let Some(active_color) = state.active_color else {
        // Opening Wild card allows any card to be played first.
        return true;
    };
    if card.color == Some(active_color) {
        return true;
    }
    state
        .discard
        .last()
        .is_some_and(|top| !top.kind.is_wild() && card.kind == top.kind)
}

fn can_jump_in_at(state: &UnoState, player_idx: usize, card_index: usize) -> bool {
    if state.phase != UnoPhase::Playing
        || !state.rules.jump_in
        || player_idx == state.active_player_idx
        || state.pending_draw > 0
        || state.drawn_card_index.is_some()
    {
        return false;
    }
    let (Some(&card), Some(&top)) = (
        state.hands[player_idx].get(card_index),
        state.discard.last(),
    ) else {
        return false;
    };
    card.matches_jump_in(top)
}

fn can_player_call_uno(state: &UnoState, player_idx: usize) -> bool {
    if state.phase != UnoPhase::Playing {
        return false;
    }
    match state.hands[player_idx].len() {
        1 => !state.uno_called_badge[player_idx] || state.uno_vulnerable[player_idx],
        2 => !state.uno_precalled[player_idx],
        _ => false,
    }
}

fn build_seat_views(state: &UnoState) -> Vec<UnoSeatView> {
    state
        .players
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            let count = state.hands[idx].len();
            UnoSeatView {
                id: p.id.clone(),
                name: p.name.clone(),
                avatar: p.avatar,
                is_bot: p.is_bot,
                hand_count: count,
                total_score: state.total_scores[idx],
                called_uno: count == 1 && state.uno_called_badge[idx],
                is_catchable_uno: state.rules.uno_call_penalty
                    && count == 1
                    && state.uno_vulnerable[idx],
            }
        })
        .collect()
}

fn uno_scene_card(card: UnoCard, owner_id: Option<PlayerId>) -> SceneCard {
    SceneCard::face_up(
        card.card_key(),
        card.label(),
        card.sublabel(),
        card.accent_hex(),
        owner_id,
    )
}

const fn card_play_sfx(kind: UnoCardKind) -> SfxCue {
    match kind {
        UnoCardKind::Skip | UnoCardKind::Reverse => SfxCue::SkipReverse,
        UnoCardKind::DrawTwo | UnoCardKind::WildDrawFour => SfxCue::DrawPenalty,
        UnoCardKind::Wild => SfxCue::AbilityTrigger,
        UnoCardKind::Number(_) => SfxCue::CardFlip,
    }
}

const fn active_color_hex(color: Option<UnoColor>) -> &'static str {
    match color {
        Some(c) => c.accent_hex(),
        None => WILD_ACCENT_HEX,
    }
}

const fn next_idx(from: usize, direction: UnoDirection, count: usize) -> usize {
    match direction {
        UnoDirection::Clockwise => (from + 1) % count,
        UnoDirection::CounterClockwise => (from + count - 1) % count,
    }
}

fn player_index(state: &UnoState, player_id: &PlayerId) -> Option<usize> {
    state.players.iter().position(|p| &p.id == player_id)
}
