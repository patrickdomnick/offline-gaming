use crate::bot::bot_decide;
use crate::rules::{GAME_ID, NopeRules, built_in_presets, rule_schema};
use crate::types::{
    ActiveRequirement, NopeAction, NopeCard, NopeCardKind, NopeColor, NopePhase,
    NopePlayerTableView, NopePlayerView, NopeRoundSummary, NopeTvView, PlayerRoundStanding,
};
use platform_core::{
    CardKeySpec, GameActionError, GameDescriptor, GameEvent, GameModule, PlayerId, PlayerInfo,
    RuleValue, SceneCard, SceneSeat, SceneStanding, SeatCardLayout, SfxCue, TableSceneSpec,
};
use rand::SeedableRng;
use rand::seq::SliceRandom;
use rand_chacha::ChaCha8Rng;
use std::collections::{BTreeMap, BTreeSet};

/// Minimum and maximum seats supported by NOPE!.
pub const MIN_PLAYERS: usize = 2;
pub const MAX_PLAYERS: usize = 6;

/// Complete authoritative state for a NOPE! match.
#[derive(Debug, Clone)]
pub struct NopeState {
    pub rules: NopeRules,
    pub players: Vec<PlayerInfo>,
    pub phase: NopePhase,
    pub round_number: u16,
    pub round_seed: u64,
    pub reshuffle_count: u64,
    pub deck: Vec<NopeCard>,
    pub discard: Vec<NopeCard>,
    pub hands: Vec<Vec<NopeCard>>,
    pub eliminated: Vec<bool>,
    pub round_wins: Vec<u8>,
    pub start_player_idx: usize,
    pub active_player_idx: usize,
    pub drew_this_turn: bool,
    pub active_nominate_req: Option<(Vec<NopeColor>, u8)>,
    pub nominated_by: Option<PlayerId>,
    pub stalemate_any_single: bool,
    pub consecutive_empty_nopes: usize,
    pub turns_completed: u32,
    pub last_round_summary: Option<NopeRoundSummary>,
    pub winner_ids: Vec<PlayerId>,
}

/// Builds the official 104-card NOPE! deck (92 number/color cards + 12 action cards).
pub fn build_standard_deck() -> Vec<NopeCard> {
    build_deck(true)
}

/// Builds a NOPE! deck with or without the 12 action cards (`104` vs `92` cards).
pub fn build_deck(action_cards_enabled: bool) -> Vec<NopeCard> {
    let mut deck = Vec::with_capacity(if action_cards_enabled { 104 } else { 92 });

    // 32 single-color cards: 4 colors * (count 1: 3, count 2: 3, count 3: 2).
    for color in NopeColor::ALL {
        for _ in 0..3 {
            deck.push(NopeCard::single(color, 1));
        }
        for _ in 0..3 {
            deck.push(NopeCard::single(color, 2));
        }
        for _ in 0..2 {
            deck.push(NopeCard::single(color, 3));
        }
    }

    // 60 dual-color cards: 6 pairs * (count 1: 4, count 2: 4, count 3: 2).
    for (color_a, color_b) in NopeColor::PAIRS {
        for _ in 0..4 {
            deck.push(NopeCard::dual(color_a, color_b, 1));
        }
        for _ in 0..4 {
            deck.push(NopeCard::dual(color_a, color_b, 2));
        }
        for _ in 0..2 {
            deck.push(NopeCard::dual(color_a, color_b, 3));
        }
    }

    debug_assert_eq!(deck.len(), 92);

    if action_cards_enabled {
        for _ in 0..4 {
            deck.push(NopeCard::reset());
        }
        for color in NopeColor::ALL {
            deck.push(NopeCard::invisible(color));
        }
        for _ in 0..4 {
            deck.push(NopeCard::nominate());
        }
        debug_assert_eq!(deck.len(), 104);
    }

    deck
}

/// Builds the 37 canonical card slot keys for Visual Packs and mod editors.
fn build_card_keys() -> Vec<CardKeySpec> {
    let mut keys = Vec::with_capacity(37);
    keys.push(CardKeySpec::new("back", "Card Back", "Back"));

    for color in NopeColor::ALL {
        for count in 1..=3u8 {
            keys.push(CardKeySpec::new(
                format!("c_{}_{}", color.as_str(), count),
                format!("{} {}", color.upper_label(), count),
                "Single",
            ));
        }
    }

    for (color_a, color_b) in NopeColor::PAIRS {
        for count in 1..=3u8 {
            keys.push(CardKeySpec::new(
                format!("d_{}_{}_{}", color_a.as_str(), color_b.as_str(), count),
                format!(
                    "{} / {} {}",
                    color_a.upper_label(),
                    color_b.upper_label(),
                    count
                ),
                "Dual",
            ));
        }
    }

    keys.push(CardKeySpec::new("act_reset", "RESET", "Action"));
    for color in NopeColor::ALL {
        keys.push(CardKeySpec::new(
            format!("act_invisible_{}", color.as_str()),
            format!("INVISIBLE {}", color.upper_label()),
            "Action",
        ));
    }
    keys.push(CardKeySpec::new("act_nominate", "NOMINATE", "Action"));

    debug_assert_eq!(keys.len(), 37);
    keys
}

/// Unit plugin implementing [`GameModule`] for NOPE!.
#[derive(Debug, Default, Clone, Copy)]
pub struct NopeGame;

impl GameModule for NopeGame {
    type State = NopeState;
    type Action = NopeAction;
    type PlayerView = NopePlayerView;
    type TvView = NopeTvView;

    fn descriptor(&self) -> GameDescriptor {
        GameDescriptor {
            id: GAME_ID.into(),
            name: "NOPE!".into(),
            tagline:
                "Keep cards in your hand — hit zero and you're out! Last player standing wins."
                    .into(),
            min_players: MIN_PLAYERS,
            max_players: MAX_PLAYERS,
            rule_schema: rule_schema(),
            default_rules: NopeRules::default().to_map(),
            built_in_presets: built_in_presets(),
            card_keys: build_card_keys(),
        }
    }

    fn validate_rules(&self, rules: &BTreeMap<String, RuleValue>) -> Result<(), String> {
        NopeRules::from_map(rules).map(|_| ())
    }

    fn new_match(
        &self,
        players: &[PlayerInfo],
        rules: &BTreeMap<String, RuleValue>,
        seed: u64,
    ) -> Result<Self::State, String> {
        if players.len() < MIN_PLAYERS || players.len() > MAX_PLAYERS {
            return Err(format!(
                "NOPE! requires {MIN_PLAYERS}..={MAX_PLAYERS} players, got {}",
                players.len()
            ));
        }
        let parsed_rules = NopeRules::from_map(rules)?;
        let count = players.len();
        let hand_size = parsed_rules.effective_starting_hand_size(count) as usize;
        let (deck, discard, hands) =
            deal_round(count, parsed_rules.action_cards_enabled, hand_size, seed);

        Ok(NopeState {
            rules: parsed_rules,
            players: players.to_vec(),
            phase: NopePhase::Playing,
            round_number: 1,
            round_seed: seed,
            reshuffle_count: 0,
            deck,
            discard,
            hands,
            eliminated: vec![false; count],
            round_wins: vec![0; count],
            start_player_idx: 0,
            active_player_idx: 0,
            drew_this_turn: false,
            active_nominate_req: None,
            nominated_by: None,
            stalemate_any_single: false,
            consecutive_empty_nopes: 0,
            turns_completed: 0,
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
            NopePhase::Playing => apply_playing_action(state, player_id, action),
            NopePhase::RoundEnd => Err(GameActionError::InvalidPhase(
                "round has ended; start the next round".into(),
            )),
            NopePhase::GameOver => Err(GameActionError::InvalidPhase(
                "match is already over".into(),
            )),
        }
    }

    fn start_next_round(
        &self,
        state: &mut Self::State,
        seed: u64,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        if state.phase != NopePhase::RoundEnd {
            return Err(GameActionError::InvalidPhase(
                "can only start next round from round_end phase".into(),
            ));
        }

        let count = state.players.len();
        let next_starter = (state.start_player_idx + 1) % count;
        let hand_size = state.rules.effective_starting_hand_size(count) as usize;
        let (deck, discard, hands) =
            deal_round(count, state.rules.action_cards_enabled, hand_size, seed);

        state.round_number = state.round_number.saturating_add(1);
        state.round_seed = seed;
        state.reshuffle_count = 0;
        state.deck = deck;
        state.discard = discard;
        state.hands = hands;
        state.eliminated = vec![false; count];
        state.start_player_idx = next_starter;
        state.active_player_idx = next_starter;
        state.drew_this_turn = false;
        state.active_nominate_req = None;
        state.nominated_by = None;
        state.stalemate_any_single = false;
        state.consecutive_empty_nopes = 0;
        state.turns_completed = 0;
        state.phase = NopePhase::Playing;

        let starter_name = &state.players[next_starter].name;
        let req = current_requirement(state);
        Ok(vec![GameEvent::public(
            format!(
                "Round {} begins! {starter_name} goes first — {}.",
                state.round_number, req.badge_text
            ),
            SfxCue::CardDeal,
        )])
    }

    fn project_for_player(
        &self,
        state: &Self::State,
        viewer: Option<&PlayerId>,
    ) -> Self::PlayerView {
        let count = state.players.len();
        let active_player_id = state.players[state.active_player_idx].id.clone();
        let requirement = current_requirement(state);
        let viewer_idx = viewer.and_then(|v| state.players.iter().position(|p| &p.id == v));
        let viewer_hand = viewer_idx
            .map(|idx| state.hands[idx].clone())
            .unwrap_or_default();

        let is_active_viewer = state.phase == NopePhase::Playing
            && viewer_idx == Some(state.active_player_idx)
            && !state.eliminated[state.active_player_idx];

        let (can_play_set, can_play_action, must_draw, can_say_nope, drew_this_turn) =
            if is_active_viewer {
                let hand = &state.hands[state.active_player_idx];
                let has_other_active = active_player_count(state) > 1;
                let play_set = has_valid_set(hand, &requirement);
                let play_action = has_valid_action(hand, &requirement, has_other_active);
                let can_play = play_set || play_action;
                let can_draw = can_draw_from_piles(state);
                let must_draw = !can_play && !state.drew_this_turn && can_draw;
                let can_nope = !can_play && (state.drew_this_turn || !can_draw);
                (
                    play_set,
                    play_action,
                    must_draw,
                    can_nope,
                    state.drew_this_turn,
                )
            } else {
                (false, false, false, false, false)
            };

        NopePlayerView {
            phase: state.phase,
            round_number: state.round_number,
            rules: state.rules.clone(),
            effective_starting_hand_size: state.rules.effective_starting_hand_size(count),
            draw_penalty_count: state.rules.draw_penalty_count(count) as u8,
            deck_count: state.deck.len(),
            discard_top: state.discard.last().cloned(),
            underlying_card: underlying_card_if_invisible(state),
            discard_count: state.discard.len(),
            requirement,
            nominated_by: state.nominated_by.clone(),
            active_player_id,
            players: build_player_table_views(state),
            viewer_id: viewer.cloned(),
            viewer_hand,
            can_play_set,
            can_play_action,
            must_draw,
            can_say_nope,
            drew_this_turn,
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_for_tv(&self, state: &Self::State) -> Self::TvView {
        let count = state.players.len();
        NopeTvView {
            phase: state.phase,
            round_number: state.round_number,
            rules: state.rules.clone(),
            effective_starting_hand_size: state.rules.effective_starting_hand_size(count),
            draw_penalty_count: state.rules.draw_penalty_count(count) as u8,
            deck_count: state.deck.len(),
            discard_top: state.discard.last().cloned(),
            underlying_card: underlying_card_if_invisible(state),
            discard_count: state.discard.len(),
            requirement: current_requirement(state),
            nominated_by: state.nominated_by.clone(),
            active_player_id: state.players[state.active_player_idx].id.clone(),
            players: build_player_table_views(state),
            drew_this_turn: state.drew_this_turn,
            last_round_summary: state.last_round_summary.clone(),
            winner_ids: state.winner_ids.clone(),
        }
    }

    fn project_table_scene(&self, state: &Self::State) -> TableSceneSpec {
        let requirement = current_requirement(state);
        let phase_label = match state.phase {
            NopePhase::Playing => requirement.badge_text.clone(),
            NopePhase::RoundEnd => "ROUND END".to_owned(),
            NopePhase::GameOver => "GAME OVER".to_owned(),
        };

        let (banner_text, banner_accent_hex) = if state.phase == NopePhase::Playing {
            let active_name = &state.players[state.active_player_idx].name;
            let text = if state.nominated_by.is_some() {
                format!("{active_name} NOMINATED: {}", requirement.badge_text)
            } else {
                format!("{active_name}: {}", requirement.badge_text)
            };
            let accent = if requirement.any_single {
                "#a855f7".to_owned()
            } else {
                requirement
                    .colors
                    .first()
                    .map(|c| c.accent_hex().to_owned())
                    .unwrap_or_else(|| "#ffd43b".to_owned())
            };
            (Some(text), Some(accent))
        } else {
            (None, None)
        };

        let discard_top = state.discard.last().map(|c| nope_scene_card(c, None));

        let center_cards = underlying_card_if_invisible(state)
            .map(|c| vec![nope_scene_card(&c, None)])
            .unwrap_or_default();

        let seats: Vec<platform_core::SceneSeat> = state
            .players
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let is_eliminated = state.eliminated[idx];
                let is_active = state.phase == NopePhase::Playing
                    && !is_eliminated
                    && idx == state.active_player_idx;
                let cards = (0..state.hands[idx].len().min(8))
                    .map(|_| SceneCard::face_down(Some(p.id.clone())))
                    .collect();
                let status_badge = if is_eliminated {
                    Some("ELIMINATED".to_owned())
                } else if is_active && state.drew_this_turn {
                    Some("DREW".to_owned())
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
                    is_highlighted: is_active && state.nominated_by.is_some(),
                    status_badge,
                    score_label: format!(
                        "{} card{} · {} wins",
                        state.hands[idx].len(),
                        if state.hands[idx].len() == 1 { "" } else { "s" },
                        state.round_wins[idx]
                    ),
                    layout: SeatCardLayout::Fan,
                    cards,
                }
            })
            .collect();

        let standings = build_scene_standings(state);
        let rule_summary = format!(
            "Actions: {} | Hand: {} | 2P Draw 2: {} | First to {} win(s)",
            if state.rules.action_cards_enabled {
                "On"
            } else {
                "Off"
            },
            state
                .rules
                .effective_starting_hand_size(state.players.len()),
            if state.rules.two_player_double_draw {
                "On"
            } else {
                "Off"
            },
            state.rules.rounds_to_win,
        );

        let show_podium = matches!(state.phase, NopePhase::RoundEnd | NopePhase::GameOver);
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
        let min_hand = state
            .hands
            .iter()
            .enumerate()
            .filter(|(i, _)| !state.eliminated[*i])
            .map(|(_, h)| h.len())
            .min()
            .unwrap_or(5);
        let stage_mode = if show_podium {
            platform_core::StageMode::RoundPodium
        } else if state.nominated_by.is_some() {
            platform_core::StageMode::DuelFocus
        } else {
            platform_core::StageMode::TableRing
        };
        let tension_level = if min_hand <= 1 {
            92
        } else if min_hand == 2 {
            72
        } else if min_hand == 3 {
            50
        } else {
            28
        };
        TableSceneSpec {
            game_id: GAME_ID.to_owned(),
            game_title: "NOPE!".to_owned(),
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
            can_next_round: state.phase == NopePhase::RoundEnd,
            match_over: state.phase == NopePhase::GameOver,
            rule_summary,
            current_player_id: current_player_id.clone(),
            next_player_id,
            turn_direction: platform_core::TurnDirection::Clockwise,
            stage_mode,
            tension_level,
            focus_player_id: current_player_id,
            secondary_player_id: state.nominated_by.clone(),
            show_direction_ring: false,
            ..TableSceneSpec::default()
        }
    }

    fn is_match_over(&self, state: &Self::State) -> bool {
        state.phase == NopePhase::GameOver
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

/// Computes the active requirement on the table from any Nominate override,
/// stalemate reset, or the topmost non-`Invisible` card in the discard pile.
pub fn current_requirement(state: &NopeState) -> ActiveRequirement {
    if state.stalemate_any_single {
        return ActiveRequirement::any_single();
    }

    if let Some((ref colors, count)) = state.active_nominate_req {
        return ActiveRequirement::colored(colors.clone(), count);
    }

    // Walk down the discard pile, skipping any `Invisible` cards on top.
    if let Some(effective_card) = state
        .discard
        .iter()
        .rev()
        .find(|c| !matches!(c.kind, NopeCardKind::Invisible { .. }))
    {
        return match effective_card.kind {
            NopeCardKind::Single { color, count } => ActiveRequirement::colored(vec![color], count),
            NopeCardKind::Dual {
                color_a,
                color_b,
                count,
            } => ActiveRequirement::colored(vec![color_a, color_b], count),
            NopeCardKind::Reset | NopeCardKind::Nominate => ActiveRequirement::any_single(),
            NopeCardKind::Invisible { .. } => unreachable!("filtered out above"),
        };
    }

    // First card(s) of the round are exclusively `Invisible`: match its color x 1.
    if let Some(first_inv) = state.discard.first()
        && let NopeCardKind::Invisible { color } = first_inv.kind
    {
        return ActiveRequirement::colored(vec![color], 1);
    }

    ActiveRequirement::any_single()
}

/// Returns the effective underlying card when the top discard card is `Invisible`.
pub fn underlying_card_if_invisible(state: &NopeState) -> Option<NopeCard> {
    let top = state.discard.last()?;
    if !matches!(top.kind, NopeCardKind::Invisible { .. }) {
        return None;
    }
    state
        .discard
        .iter()
        .rev()
        .find(|c| !matches!(c.kind, NopeCardKind::Invisible { .. }))
        .cloned()
}

/// Returns `true` if at least one card can be drawn (either from `deck` or by reshuffling `discard`).
pub fn can_draw_from_piles(state: &NopeState) -> bool {
    !state.deck.is_empty() || preserve_from_index(&state.discard) > 0
}

/// Checks whether `hand` contains at least one valid `PlaySet` for `req` in `O(n)`.
pub fn has_valid_set(hand: &[NopeCard], req: &ActiveRequirement) -> bool {
    if req.any_single {
        return hand
            .iter()
            .any(|c| !matches!(c.kind, NopeCardKind::Nominate));
    }
    let needed = req.count as usize;
    req.colors
        .iter()
        .any(|&req_color| hand.iter().filter(|c| c.matches_color(req_color)).count() >= needed)
}

/// Checks whether `hand` contains at least one valid `PlayAction` card for `req`.
pub fn has_valid_action(
    hand: &[NopeCard],
    req: &ActiveRequirement,
    has_other_active: bool,
) -> bool {
    hand.iter().any(|card| match card.kind {
        NopeCardKind::Reset => true,
        NopeCardKind::Nominate => has_other_active,
        NopeCardKind::Invisible { color } => req.any_single || req.colors.contains(&color),
        NopeCardKind::Single { .. } | NopeCardKind::Dual { .. } => false,
    })
}

fn deal_round(
    player_count: usize,
    action_cards_enabled: bool,
    hand_size: usize,
    seed: u64,
) -> (Vec<NopeCard>, Vec<NopeCard>, Vec<Vec<NopeCard>>) {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut deck = build_deck(action_cards_enabled);
    deck.shuffle(&mut rng);

    let mut hands = vec![Vec::with_capacity(hand_size); player_count];
    for _ in 0..hand_size {
        for hand in &mut hands {
            let card = deck
                .pop()
                .expect("NOPE! deck always holds enough cards for dealt hands");
            hand.push(card);
        }
    }

    let first_discard = deck
        .pop()
        .expect("NOPE! deck always leaves a starting discard card");
    (deck, vec![first_discard], hands)
}

fn active_player_count(state: &NopeState) -> usize {
    state.eliminated.iter().filter(|&&e| !e).count()
}

fn player_index(state: &NopeState, player_id: &PlayerId) -> Option<usize> {
    state.players.iter().position(|p| &p.id == player_id)
}

fn next_active_player_after(state: &NopeState, from_idx: usize) -> usize {
    let count = state.players.len();
    for offset in 1..=count {
        let idx = (from_idx + offset) % count;
        if !state.eliminated[idx] {
            return idx;
        }
    }
    from_idx
}

/// Index of the earliest discard card that must remain on the table during reshuffle
/// (the topmost non-`Invisible` card, plus any `Invisible` cards resting above it).
fn preserve_from_index(discard: &[NopeCard]) -> usize {
    discard
        .iter()
        .rposition(|c| !matches!(c.kind, NopeCardKind::Invisible { .. }))
        .unwrap_or(0)
}

fn reshuffle_discard_into_deck(state: &mut NopeState) -> usize {
    let split_at = preserve_from_index(&state.discard);
    if split_at == 0 {
        return 0;
    }

    let mut recycled: Vec<NopeCard> = state.discard.drain(0..split_at).collect();
    state.reshuffle_count = state.reshuffle_count.saturating_add(1);
    let mix_seed = state
        .round_seed
        .wrapping_add(state.reshuffle_count.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut rng = ChaCha8Rng::seed_from_u64(mix_seed);
    recycled.shuffle(&mut rng);
    let count = recycled.len();
    state.deck.extend(recycled);
    count
}

fn draw_one_card(state: &mut NopeState) -> Option<NopeCard> {
    if state.deck.is_empty() {
        reshuffle_discard_into_deck(state);
    }
    state.deck.pop()
}

fn remove_indices_ordered(hand: &mut Vec<NopeCard>, indices: &[usize]) -> Vec<NopeCard> {
    let played: Vec<NopeCard> = indices.iter().map(|&i| hand[i].clone()).collect();
    let mut desc = indices.to_vec();
    desc.sort_unstable_by(|a, b| b.cmp(a));
    for idx in desc {
        hand.remove(idx);
    }
    played
}

fn apply_playing_action(
    state: &mut NopeState,
    player_id: &PlayerId,
    action: NopeAction,
) -> Result<Vec<GameEvent>, GameActionError> {
    let active_idx = state.active_player_idx;
    if &state.players[active_idx].id != player_id {
        return Err(GameActionError::NotYourTurn);
    }
    if state.eliminated[active_idx] {
        return Err(GameActionError::InvalidPhase(
            "eliminated player cannot act".into(),
        ));
    }

    match action {
        NopeAction::PlaySet { card_indices } => apply_play_set(state, active_idx, card_indices),
        NopeAction::PlayAction {
            card_index,
            nominate_target,
            nominate_color,
            nominate_count,
        } => apply_play_action(
            state,
            active_idx,
            card_index,
            nominate_target,
            nominate_color,
            nominate_count,
        ),
        NopeAction::DrawCard => apply_draw_card(state, active_idx),
        NopeAction::SayNope => apply_say_nope(state, active_idx),
    }
}

fn apply_play_set(
    state: &mut NopeState,
    active_idx: usize,
    card_indices: Vec<usize>,
) -> Result<Vec<GameEvent>, GameActionError> {
    if card_indices.is_empty() {
        return Err(GameActionError::InvalidPayload(
            "card_indices must not be empty".into(),
        ));
    }

    let hand_len = state.hands[active_idx].len();
    let mut seen = BTreeSet::new();
    for &idx in &card_indices {
        if idx >= hand_len {
            return Err(GameActionError::InvalidTarget(format!(
                "card index {idx} out of bounds for hand size {hand_len}"
            )));
        }
        if !seen.insert(idx) {
            return Err(GameActionError::InvalidPayload(format!(
                "duplicate card index {idx}"
            )));
        }
    }

    let req = current_requirement(state);
    if req.any_single {
        if card_indices.len() != 1 {
            return Err(GameActionError::RuleViolation(
                "must play exactly 1 card after Reset".into(),
            ));
        }
        let card = &state.hands[active_idx][card_indices[0]];
        if matches!(card.kind, NopeCardKind::Nominate) {
            return Err(GameActionError::RuleViolation(
                "use play_action with nominate_target, nominate_color, and nominate_count for Nominate".into(),
            ));
        }
    } else {
        if card_indices.len() != req.count as usize {
            return Err(GameActionError::RuleViolation(format!(
                "must play {} card(s) to satisfy '{}'",
                req.count, req.badge_text
            )));
        }
        let matches_single_req_color = req.colors.iter().any(|&req_color| {
            card_indices
                .iter()
                .all(|&idx| state.hands[active_idx][idx].matches_color(req_color))
        });
        if !matches_single_req_color {
            return Err(GameActionError::RuleViolation(format!(
                "all played cards must share one color from '{}' (cannot mix colors)",
                req.badge_text
            )));
        }
    }

    let played = remove_indices_ordered(&mut state.hands[active_idx], &card_indices);
    let any_non_invisible = played
        .iter()
        .any(|c| !matches!(c.kind, NopeCardKind::Invisible { .. }));
    let sfx = if matches!(
        played.last().map(|c| &c.kind),
        Some(NopeCardKind::Reset | NopeCardKind::Invisible { .. })
    ) {
        SfxCue::AbilityTrigger
    } else {
        SfxCue::CardFlip
    };
    let top_key = played
        .last()
        .map(|c| c.card_key.clone())
        .unwrap_or_else(|| "back".to_owned());
    let played_count = played.len();
    state.discard.extend(played);

    if any_non_invisible {
        state.active_nominate_req = None;
        state.nominated_by = None;
        state.stalemate_any_single = false;
    }
    state.consecutive_empty_nopes = 0;

    let name = state.players[active_idx].name.clone();
    let actor_id = state.players[active_idx].id.clone();
    let new_req = current_requirement(state);
    let mut events = vec![
        GameEvent::public(
            format!(
                "{name} played {played_count} card(s) — now {}.",
                new_req.badge_text
            ),
            sfx,
        )
        .with_animation(platform_core::SceneAnimationHint::MoveCard {
            from: platform_core::SceneZone::Hand {
                player_id: actor_id,
                slot: 0,
            },
            to: platform_core::SceneZone::Discard,
            card_key: top_key,
            face_up: true,
            count: played_count.min(u8::MAX as usize) as u8,
        }),
    ];

    events.extend(finish_play_and_advance(state, active_idx, None));
    Ok(events)
}

fn apply_play_action(
    state: &mut NopeState,
    active_idx: usize,
    card_index: usize,
    nominate_target: Option<PlayerId>,
    nominate_color: Option<NopeColor>,
    nominate_count: Option<u8>,
) -> Result<Vec<GameEvent>, GameActionError> {
    let hand_len = state.hands[active_idx].len();
    if card_index >= hand_len {
        return Err(GameActionError::InvalidTarget(format!(
            "card index {card_index} out of bounds for hand size {hand_len}"
        )));
    }

    let req = current_requirement(state);
    let card_kind = state.hands[active_idx][card_index].kind;
    let name = state.players[active_idx].name.clone();

    match card_kind {
        NopeCardKind::Reset => {
            let card = state.hands[active_idx].remove(card_index);
            state.discard.push(card);
            state.active_nominate_req = None;
            state.nominated_by = None;
            state.stalemate_any_single = false;
            state.consecutive_empty_nopes = 0;

            let mut events = vec![GameEvent::public(
                format!("{name} played RESET! Next player may play ANY 1 card."),
                SfxCue::AbilityTrigger,
            )];
            events.extend(finish_play_and_advance(state, active_idx, None));
            Ok(events)
        }
        NopeCardKind::Invisible { color } => {
            if !req.any_single && !req.colors.contains(&color) {
                return Err(GameActionError::RuleViolation(format!(
                    "INVISIBLE ({}) cannot be played on '{}'",
                    color.upper_label(),
                    req.badge_text
                )));
            }
            let card = state.hands[active_idx].remove(card_index);
            state.discard.push(card);
            // Preserve `active_nominate_req`, `nominated_by`, and `stalemate_any_single`
            // so the next player still matches what lies underneath.
            state.consecutive_empty_nopes = 0;

            let new_req = current_requirement(state);
            let mut events = vec![GameEvent::public(
                format!(
                    "{name} played INVISIBLE ({})! Next player matches underneath: {}.",
                    color.upper_label(),
                    new_req.badge_text
                ),
                SfxCue::AbilityTrigger,
            )];
            events.extend(finish_play_and_advance(state, active_idx, None));
            Ok(events)
        }
        NopeCardKind::Nominate => {
            let target_id = nominate_target.ok_or_else(|| {
                GameActionError::InvalidPayload("nominate_target is required for Nominate".into())
            })?;
            let color = nominate_color.ok_or_else(|| {
                GameActionError::InvalidPayload("nominate_color is required for Nominate".into())
            })?;
            let count = nominate_count.ok_or_else(|| {
                GameActionError::InvalidPayload("nominate_count is required for Nominate".into())
            })?;
            if !(1..=3).contains(&count) {
                return Err(GameActionError::InvalidPayload(format!(
                    "nominate_count must be 1..=3, got {count}"
                )));
            }
            let target_idx = player_index(state, &target_id)
                .ok_or_else(|| GameActionError::InvalidTarget("unknown nominate target".into()))?;
            if target_idx == active_idx {
                return Err(GameActionError::InvalidTarget(
                    "cannot nominate yourself".into(),
                ));
            }
            if state.eliminated[target_idx] {
                return Err(GameActionError::InvalidTarget(
                    "cannot nominate an eliminated player".into(),
                ));
            }

            let card = state.hands[active_idx].remove(card_index);
            state.discard.push(card);
            state.active_nominate_req = Some((vec![color], count));
            state.nominated_by = Some(state.players[active_idx].id.clone());
            state.stalemate_any_single = false;
            state.consecutive_empty_nopes = 0;

            let target_name = state.players[target_idx].name.clone();
            let mut events = vec![GameEvent::public(
                format!(
                    "{name} played NOMINATE! {target_name} must play {count} {}!",
                    color.upper_label()
                ),
                SfxCue::AbilityTrigger,
            )];
            events.extend(finish_play_and_advance(state, active_idx, Some(target_idx)));
            Ok(events)
        }
        NopeCardKind::Single { .. } | NopeCardKind::Dual { .. } => {
            Err(GameActionError::RuleViolation(
                "only action cards (Reset, Invisible, Nominate) can be played via play_action"
                    .into(),
            ))
        }
    }
}

fn apply_draw_card(
    state: &mut NopeState,
    active_idx: usize,
) -> Result<Vec<GameEvent>, GameActionError> {
    if state.drew_this_turn {
        return Err(GameActionError::RuleViolation(
            "already drew this turn; play a valid move or say NOPE!".into(),
        ));
    }

    let req = current_requirement(state);
    let has_other_active = active_player_count(state) > 1;
    let hand = &state.hands[active_idx];
    if has_valid_set(hand, &req) || has_valid_action(hand, &req, has_other_active) {
        return Err(GameActionError::RuleViolation(
            "you have a valid play and must play instead of drawing".into(),
        ));
    }

    if !can_draw_from_piles(state) {
        return Err(GameActionError::RuleViolation(
            "no cards left to draw; submit say_nope".into(),
        ));
    }

    let draw_count = state.rules.draw_penalty_count(state.players.len());
    let mut drawn = 0usize;
    for _ in 0..draw_count {
        let Some(card) = draw_one_card(state) else {
            break;
        };
        state.hands[active_idx].push(card);
        drawn += 1;
    }

    state.drew_this_turn = true;
    state.consecutive_empty_nopes = 0;

    let name = &state.players[active_idx].name;
    let hand_after = &state.hands[active_idx];
    let can_play_now =
        has_valid_set(hand_after, &req) || has_valid_action(hand_after, &req, has_other_active);

    let msg = if can_play_now {
        format!("{name} drew {drawn} card(s) and must now play!")
    } else {
        format!("{name} drew {drawn} card(s) and still can't play — say NOPE!")
    };
    Ok(vec![
        GameEvent::public(msg, SfxCue::CardFlip).with_animation(
            platform_core::SceneAnimationHint::MoveCard {
                from: platform_core::SceneZone::Deck,
                to: platform_core::SceneZone::Hand {
                    player_id: state.players[active_idx].id.clone(),
                    slot: 0,
                },
                card_key: "back".to_owned(),
                face_up: false,
                count: drawn.min(u8::MAX as usize) as u8,
            },
        ),
    ])
}

fn apply_say_nope(
    state: &mut NopeState,
    active_idx: usize,
) -> Result<Vec<GameEvent>, GameActionError> {
    let req = current_requirement(state);
    let has_other_active = active_player_count(state) > 1;
    let hand = &state.hands[active_idx];
    if has_valid_set(hand, &req) || has_valid_action(hand, &req, has_other_active) {
        return Err(GameActionError::RuleViolation(
            "you have a valid play and must play instead of saying NOPE!".into(),
        ));
    }
    if !state.drew_this_turn && can_draw_from_piles(state) {
        return Err(GameActionError::RuleViolation(
            "you must draw before saying NOPE!".into(),
        ));
    }

    let name = state.players[active_idx].name.clone();
    let mut events = vec![GameEvent::public(
        format!("{name} says NOPE!"),
        SfxCue::NopeInterrupt,
    )];

    if !state.drew_this_turn {
        state.consecutive_empty_nopes = state.consecutive_empty_nopes.saturating_add(1);
        if state.consecutive_empty_nopes >= active_player_count(state) {
            state.stalemate_any_single = true;
            state.active_nominate_req = None;
            state.nominated_by = None;
            state.consecutive_empty_nopes = 0;
            events.push(GameEvent::public(
                "Table locked with empty deck! Next player may play ANY 1 card.".to_owned(),
                SfxCue::AbilityTrigger,
            ));
        }
    } else {
        state.consecutive_empty_nopes = 0;
    }

    state.active_player_idx = next_active_player_after(state, active_idx);
    state.drew_this_turn = false;
    state.turns_completed = state.turns_completed.saturating_add(1);

    Ok(events)
}

fn finish_play_and_advance(
    state: &mut NopeState,
    actor_idx: usize,
    override_next_idx: Option<usize>,
) -> Vec<GameEvent> {
    let mut events = Vec::new();
    state.turns_completed = state.turns_completed.saturating_add(1);
    state.drew_this_turn = false;

    if state.hands[actor_idx].is_empty() {
        state.eliminated[actor_idx] = true;
        let actor_name = &state.players[actor_idx].name;
        events.push(GameEvent::public(
            format!("{actor_name} ran out of cards and is ELIMINATED!"),
            SfxCue::Bust,
        ));
    }

    if active_player_count(state) <= 1 {
        events.extend(end_round(state));
        return events;
    }

    state.active_player_idx = match override_next_idx {
        Some(target_idx) if !state.eliminated[target_idx] => target_idx,
        _ => next_active_player_after(state, actor_idx),
    };
    events
}

fn end_round(state: &mut NopeState) -> Vec<GameEvent> {
    let round_winners: Vec<usize> = state
        .players
        .iter()
        .enumerate()
        .filter_map(|(idx, _)| (!state.eliminated[idx]).then_some(idx))
        .collect();

    for &idx in &round_winners {
        state.round_wins[idx] = state.round_wins[idx].saturating_add(1);
    }

    let round_winner_ids: Vec<PlayerId> = round_winners
        .iter()
        .map(|&idx| state.players[idx].id.clone())
        .collect();

    let match_over = state
        .round_wins
        .iter()
        .any(|&w| w >= state.rules.rounds_to_win);

    if match_over {
        let max_wins = state.round_wins.iter().copied().max().unwrap_or(0);
        state.winner_ids = state
            .players
            .iter()
            .enumerate()
            .filter_map(|(idx, p)| (state.round_wins[idx] == max_wins).then_some(p.id.clone()))
            .collect();
        state.phase = NopePhase::GameOver;
    } else {
        state.phase = NopePhase::RoundEnd;
    }

    let standings: Vec<PlayerRoundStanding> = state
        .players
        .iter()
        .enumerate()
        .map(|(idx, p)| PlayerRoundStanding {
            player_id: p.id.clone(),
            name: p.name.clone(),
            cards_remaining: state.hands[idx].len(),
            eliminated: state.eliminated[idx],
            is_round_winner: round_winners.contains(&idx),
            round_wins: state.round_wins[idx],
            is_match_winner: state.winner_ids.contains(&p.id),
        })
        .collect();

    state.last_round_summary = Some(NopeRoundSummary {
        round_number: state.round_number,
        winner_ids: round_winner_ids.clone(),
        standings,
    });

    let winner_names: Vec<&str> = state
        .players
        .iter()
        .filter(|p| {
            if match_over {
                state.winner_ids.contains(&p.id)
            } else {
                round_winner_ids.contains(&p.id)
            }
        })
        .map(|p| p.name.as_str())
        .collect();

    if match_over {
        vec![GameEvent::public(
            format!("Match over! Winner: {}!", winner_names.join(" & ")),
            SfxCue::Victory,
        )]
    } else {
        vec![GameEvent::public(
            format!(
                "Round {} winner: {}!",
                state.round_number,
                winner_names.join(" & ")
            ),
            SfxCue::RoundEnd,
        )]
    }
}

fn build_player_table_views(state: &NopeState) -> Vec<NopePlayerTableView> {
    state
        .players
        .iter()
        .enumerate()
        .map(|(idx, p)| NopePlayerTableView {
            id: p.id.clone(),
            name: p.name.clone(),
            avatar: p.avatar,
            is_bot: p.is_bot,
            hand_count: state.hands[idx].len(),
            eliminated: state.eliminated[idx],
            round_wins: state.round_wins[idx],
            is_active: state.phase == NopePhase::Playing
                && !state.eliminated[idx]
                && idx == state.active_player_idx,
        })
        .collect()
}

fn build_scene_standings(state: &NopeState) -> Vec<SceneStanding> {
    let mut entries: Vec<SceneStanding> = state
        .players
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            let is_round_winner = state
                .last_round_summary
                .as_ref()
                .is_some_and(|s| s.winner_ids.contains(&p.id));
            let is_match_winner = state.winner_ids.contains(&p.id);
            let badge = if is_match_winner {
                "CHAMPION".to_owned()
            } else if is_round_winner && state.phase == NopePhase::RoundEnd {
                "SURVIVOR".to_owned()
            } else if state.eliminated[idx] {
                "ELIMINATED".to_owned()
            } else {
                String::new()
            };
            let delta_label = if is_round_winner && state.phase != NopePhase::Playing {
                "+1 win".to_owned()
            } else if !state.eliminated[idx] {
                format!("{} cards", state.hands[idx].len())
            } else {
                "0 cards".to_owned()
            };
            SceneStanding {
                player_id: p.id.clone(),
                name: p.name.clone(),
                avatar: p.avatar,
                score: i32::from(state.round_wins[idx]),
                delta_label,
                badge,
                is_winner: is_match_winner
                    || (state.phase == NopePhase::RoundEnd && is_round_winner),
            }
        })
        .collect();
    entries.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.is_winner.cmp(&a.is_winner))
    });
    entries
}

fn nope_scene_card(card: &NopeCard, owner_id: Option<PlayerId>) -> SceneCard {
    match card.kind {
        NopeCardKind::Single { color, count } => SceneCard::face_up(
            card.card_key.clone(),
            count.to_string(),
            Some(color.upper_label().to_owned()),
            color.accent_hex(),
            owner_id,
        ),
        NopeCardKind::Dual {
            color_a,
            color_b,
            count,
        } => SceneCard::face_up(
            card.card_key.clone(),
            count.to_string(),
            Some(format!(
                "{} / {}",
                color_a.upper_label(),
                color_b.upper_label()
            )),
            color_a.accent_hex(),
            owner_id,
        )
        .with_secondary_accent(Some(color_b.accent_hex().to_owned())),
        NopeCardKind::Reset => SceneCard::face_up(
            card.card_key.clone(),
            "RESET",
            Some("ANY 1".to_owned()),
            "#a855f7",
            owner_id,
        ),
        NopeCardKind::Invisible { color } => SceneCard::face_up(
            card.card_key.clone(),
            "INVIS",
            Some(color.upper_label().to_owned()),
            color.accent_hex(),
            owner_id,
        ),
        NopeCardKind::Nominate => SceneCard::face_up(
            card.card_key.clone(),
            "NOM",
            Some("PICK".to_owned()),
            "#ff4d9e",
            owner_id,
        ),
    }
}
