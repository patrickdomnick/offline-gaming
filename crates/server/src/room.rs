use crate::packs::{PackError, PackStore};
use crate::presets::{PresetError, PresetStore};
use crate::registry::GameRegistry;
use platform_core::{
    AvatarId, ClientMsg, EventEntry, GameDescriptor, GameEvent, HostCommand, MAX_ROOM_SEATS,
    PlayerId, PlayerInfo, PlayerRole, RoomCode, RoomSnapshot, RoomStatus, RulePreset, RuleValue,
    ServerMsg, SessionToken, SfxCue, TvSnapshot, VisualPackSummary,
};
use rand::RngCore;
use rand::rngs::OsRng;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{Notify, broadcast, mpsc, watch};
use uuid::Uuid;

const MAX_RECENT_EVENTS: usize = 12;
const MAX_NAME_CHARS: usize = 20;
const BOT_NAMES: [&str; 12] = [
    "Echo", "Pixel", "Turbo", "Byte", "Comet", "Ziggy", "Flux", "Dash", "Nova", "Blip", "Quark",
    "Orbit",
];

#[derive(Debug, Clone)]
enum ConnRole {
    Unjoined,
    Tv,
    Player(PlayerId),
}

struct ConnectionEntry {
    tx: mpsc::UnboundedSender<ServerMsg>,
    role: ConnRole,
}

struct Participant {
    id: PlayerId,
    name: String,
    avatar: AvatarId,
    is_host: bool,
    is_bot: bool,
    connected: bool,
    role: PlayerRole,
    session_token: Option<SessionToken>,
    conn_id: Option<u64>,
}

impl Participant {
    fn to_info(&self) -> PlayerInfo {
        PlayerInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            avatar: self.avatar,
            is_host: self.is_host,
            is_bot: self.is_bot,
            connected: self.connected,
            role: self.role,
        }
    }
}

struct RoomState {
    status: RoomStatus,
    selected_game_id: String,
    active_rules: BTreeMap<String, RuleValue>,
    active_preset_id: Option<String>,
    active_packs: BTreeMap<String, String>,
    participants: Vec<Participant>,
    connections: HashMap<u64, ConnectionEntry>,
    next_conn_id: u64,
    next_bot_seq: u64,
    event_seq: u64,
    recent_events: VecDeque<EventEntry>,
    active_game: Option<Box<dyn crate::registry::DynGameState>>,
    presets: PresetStore,
}

/// Shared metadata returned by HTTP `/api/info`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct RoomInfoPayload {
    pub room_code: RoomCode,
    pub lan_urls: Vec<String>,
    pub mdns_url: Option<String>,
    pub primary_join_url: String,
    pub qr_svg: String,
    pub room: RoomSnapshot,
}

/// Authoritative thread-safe handle to a single party room.
#[derive(Clone)]
pub struct RoomController {
    inner: Arc<RoomControllerInner>,
}

struct RoomControllerInner {
    state: Mutex<RoomState>,
    tv_tx: watch::Sender<TvSnapshot>,
    sfx_tx: broadcast::Sender<SfxCue>,
    bot_notify: Arc<Notify>,
    registry: GameRegistry,
    catalog: Vec<GameDescriptor>,
    packs: PackStore,
    host_urls: Vec<String>,
    mdns_url: Option<String>,
    primary_join_url: String,
    qr_svg: String,
    room_code: RoomCode,
    bot_delay_ms: u64,
}

pub struct RoomInit {
    pub room_code: RoomCode,
    pub host_urls: Vec<String>,
    pub mdns_url: Option<String>,
    pub primary_join_url: String,
    pub qr_svg: String,
    pub registry: GameRegistry,
    pub presets: PresetStore,
    pub packs: PackStore,
    pub bot_delay_ms: u64,
}

impl RoomController {
    pub fn new(
        init: RoomInit,
    ) -> (
        Self,
        watch::Receiver<TvSnapshot>,
        broadcast::Receiver<SfxCue>,
    ) {
        let catalog = init.registry.descriptors();
        let selected_game_id = init.registry.default_game_id();
        let default_game = init
            .registry
            .get(&selected_game_id)
            .expect("default game exists");
        let descriptor = default_game.descriptor();
        let active_rules = descriptor.default_rules.clone();
        let mut combined_presets = init.presets.all_presets(&catalog);
        combined_presets.extend(init.packs.bundled_presets());
        let active_preset_id =
            matching_preset_id(&selected_game_id, &active_rules, &combined_presets);

        let room_state = RoomState {
            status: RoomStatus::Lobby,
            selected_game_id,
            active_rules,
            active_preset_id,
            active_packs: BTreeMap::new(),
            participants: Vec::new(),
            connections: HashMap::new(),
            next_conn_id: 1,
            next_bot_seq: 1,
            event_seq: 0,
            recent_events: VecDeque::with_capacity(MAX_RECENT_EVENTS),
            active_game: None,
            presets: init.presets,
        };

        let initial_packs = init.packs.list_summaries();
        let initial_tv = TvSnapshot {
            host_urls: init.host_urls.clone(),
            mdns_url: init.mdns_url.clone(),
            primary_join_url: init.primary_join_url.clone(),
            qr_svg: init.qr_svg.clone(),
            room: build_room_snapshot(&init.room_code, &room_state),
            game_catalog: catalog.clone(),
            presets: combined_presets,
            visual_packs: initial_packs,
            active_pack: None,
            active_game_view: None,
            table_scene: None,
            recent_events: Vec::new(),
        };

        let (tv_tx, tv_rx) = watch::channel(initial_tv);
        let (sfx_tx, sfx_rx) = broadcast::channel(64);

        let controller = Self {
            inner: Arc::new(RoomControllerInner {
                state: Mutex::new(room_state),
                tv_tx,
                sfx_tx,
                bot_notify: Arc::new(Notify::new()),
                registry: init.registry,
                catalog,
                packs: init.packs,
                host_urls: init.host_urls,
                mdns_url: init.mdns_url,
                primary_join_url: init.primary_join_url,
                qr_svg: init.qr_svg,
                room_code: init.room_code,
                bot_delay_ms: init.bot_delay_ms,
            }),
        };

        (controller, tv_rx, sfx_rx)
    }

    pub fn room_code(&self) -> &RoomCode {
        &self.inner.room_code
    }

    pub fn game_ids(&self) -> Vec<String> {
        self.inner.registry.game_ids()
    }

    pub fn info_payload(&self) -> RoomInfoPayload {
        let state = self.lock_state();
        RoomInfoPayload {
            room_code: self.inner.room_code.clone(),
            lan_urls: self.inner.host_urls.clone(),
            mdns_url: self.inner.mdns_url.clone(),
            primary_join_url: self.inner.primary_join_url.clone(),
            qr_svg: self.inner.qr_svg.clone(),
            room: build_room_snapshot(&self.inner.room_code, &state),
        }
    }

    pub fn all_presets(&self) -> Vec<RulePreset> {
        let state = self.lock_state();
        self.combined_presets(&state)
    }

    pub fn list_visual_packs(&self) -> Vec<VisualPackSummary> {
        self.inner.packs.list_summaries()
    }

    pub fn read_pack_asset(
        &self,
        pack_id: &str,
        rel_path: &str,
    ) -> Option<(Vec<u8>, &'static str)> {
        self.inner.packs.read_asset(pack_id, rel_path)
    }

    pub fn is_host_session_token(&self, token: &str) -> bool {
        if token.trim().is_empty() {
            return false;
        }
        let state = self.lock_state();
        state.participants.iter().any(|p| {
            !p.is_bot
                && p.is_host
                && p.session_token
                    .as_ref()
                    .is_some_and(|t| t.as_str() == token)
        })
    }

    pub fn import_visual_pack_zip(&self, zip_bytes: &[u8]) -> Result<VisualPackSummary, PackError> {
        let summary = self
            .inner
            .packs
            .import_zip(zip_bytes, &self.inner.catalog)?;
        let mut state = self.lock_state();
        self.emit_public_event(
            &mut state,
            format!("Imported visual pack \"{}\".", summary.name),
            SfxCue::Join,
        );
        self.broadcast_room_updated(&state);
        Ok(summary)
    }

    pub fn reload_visual_packs_http(&self) -> Result<Vec<VisualPackSummary>, PackError> {
        let summaries = self.inner.packs.reload(&self.inner.catalog)?;
        let mut state = self.lock_state();
        state
            .active_packs
            .retain(|_, pid| summaries.iter().any(|p| p.id == *pid));
        self.broadcast_room_updated(&state);
        Ok(summaries)
    }

    pub fn delete_visual_pack_http(&self, pack_id: &str) -> Result<(), PackError> {
        self.inner.packs.delete_pack(pack_id)?;
        let mut state = self.lock_state();
        state.active_packs.retain(|_, pid| pid != pack_id);
        self.emit_public_event(
            &mut state,
            format!("Removed visual pack '{pack_id}'."),
            SfxCue::ButtonTap,
        );
        self.broadcast_room_updated(&state);
        Ok(())
    }

    fn combined_presets(&self, state: &RoomState) -> Vec<RulePreset> {
        let mut all = state.presets.all_presets(&self.inner.catalog);
        all.extend(self.inner.packs.bundled_presets());
        all
    }

    fn find_any_preset(&self, state: &RoomState, preset_id: &str) -> Option<RulePreset> {
        state
            .presets
            .find_preset(preset_id, &self.inner.catalog)
            .or_else(|| {
                self.inner
                    .packs
                    .bundled_presets()
                    .into_iter()
                    .find(|p| p.id == preset_id)
            })
    }

    fn game_seat_cap(&self, game_id: &str) -> usize {
        self.inner
            .registry
            .get(game_id)
            .map(|g| g.descriptor().max_players.min(MAX_ROOM_SEATS))
            .unwrap_or(MAX_ROOM_SEATS)
    }

    pub fn create_preset_http(
        &self,
        game_id: &str,
        name: String,
        description: String,
        values: BTreeMap<String, RuleValue>,
    ) -> Result<RulePreset, PresetError> {
        let Some(game) = self.inner.registry.get(game_id) else {
            return Err(PresetError::Invalid(format!("unknown game '{game_id}'")));
        };
        if let Err(err) = game.validate_rules(&values) {
            return Err(PresetError::Invalid(err));
        }

        let mut state = self.lock_state();
        let created = state
            .presets
            .create_preset(&game.descriptor(), name, description, values)?;
        self.broadcast_room_updated(&state);
        Ok(created)
    }

    pub fn delete_preset_http(&self, preset_id: &str) -> Result<(), PresetError> {
        let mut state = self.lock_state();
        state
            .presets
            .delete_preset(preset_id, &self.inner.catalog)?;
        if state.active_preset_id.as_deref() == Some(preset_id) {
            state.active_preset_id = None;
        }
        self.broadcast_room_updated(&state);
        Ok(())
    }

    pub fn register_connection(&self) -> (u64, mpsc::UnboundedReceiver<ServerMsg>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut state = self.lock_state();
        let conn_id = state.next_conn_id;
        state.next_conn_id += 1;
        state.connections.insert(
            conn_id,
            ConnectionEntry {
                tx,
                role: ConnRole::Unjoined,
            },
        );
        (conn_id, rx)
    }

    pub fn unregister_connection(&self, conn_id: u64) {
        let mut state = self.lock_state();
        let Some(entry) = state.connections.remove(&conn_id) else {
            return;
        };

        if let ConnRole::Player(player_id) = entry.role {
            let mut changed = false;
            let mut was_host = false;
            if let Some(p) = state.participants.iter_mut().find(|p| p.id == player_id)
                && p.conn_id == Some(conn_id)
            {
                p.conn_id = None;
                p.connected = false;
                was_host = p.is_host;
                changed = true;
            }
            if changed {
                if was_host {
                    reassign_host_if_other_connected(&mut state.participants);
                }
                self.broadcast_room_updated(&state);
            }
        }
    }

    pub fn send_parse_error(&self, conn_id: u64, message: String) {
        let state = self.lock_state();
        send_to_conn(&state, conn_id, ServerMsg::Error { message });
    }

    pub fn handle_client_msg(&self, conn_id: u64, msg: ClientMsg) {
        let mut wake_bots = false;
        {
            let mut state = self.lock_state();
            if !state.connections.contains_key(&conn_id) {
                return;
            }

            let result = match msg {
                ClientMsg::Ping => {
                    send_to_conn(&state, conn_id, ServerMsg::Pong);
                    Ok(())
                }
                ClientMsg::Join {
                    name,
                    avatar,
                    session_token,
                    as_tv,
                } => self.handle_join(&mut state, conn_id, name, avatar, session_token, as_tv),
                ClientMsg::UpdateProfile { name, avatar } => {
                    self.handle_update_profile(&mut state, conn_id, name, avatar)
                }
                ClientMsg::TransferHost { target_player_id } => self
                    .require_host(&state, conn_id)
                    .and_then(|_| self.apply_transfer_host(&mut state, &target_player_id)),
                ClientMsg::KickPlayer { target_player_id } => {
                    self.require_host(&state, conn_id).and_then(|caller_id| {
                        if caller_id == target_player_id {
                            return Err("host cannot kick themselves".to_owned());
                        }
                        self.apply_kick_player(&mut state, &target_player_id)
                    })
                }
                ClientMsg::AddBot { name } => self
                    .require_host(&state, conn_id)
                    .and_then(|_| self.apply_add_bot(&mut state, name)),
                ClientMsg::RemoveBot { bot_id } => self
                    .require_host(&state, conn_id)
                    .and_then(|_| self.apply_remove_bot(&mut state, &bot_id)),
                ClientMsg::ReplaceWithBot { target_player_id } => {
                    self.require_host(&state, conn_id).and_then(|_| {
                        let res = self.apply_replace_with_bot(&mut state, &target_player_id);
                        if res.is_ok() && state.status == RoomStatus::Playing {
                            wake_bots = true;
                        }
                        res
                    })
                }
                ClientMsg::SelectGame { game_id } => self
                    .require_host(&state, conn_id)
                    .and_then(|_| self.apply_select_game(&mut state, &game_id)),
                ClientMsg::SelectVisualPack { game_id, pack_id } => self
                    .require_host(&state, conn_id)
                    .and_then(|_| self.apply_select_visual_pack(&mut state, &game_id, pack_id)),
                ClientMsg::ReloadVisualPacks => self
                    .require_host(&state, conn_id)
                    .and_then(|_| self.apply_reload_visual_packs(&mut state)),
                ClientMsg::UpdateRules { rules } => self
                    .require_host(&state, conn_id)
                    .and_then(|_| self.apply_update_rules(&mut state, rules)),
                ClientMsg::ApplyPreset { preset_id } => self
                    .require_host(&state, conn_id)
                    .and_then(|_| self.apply_preset(&mut state, &preset_id)),
                ClientMsg::SavePreset { name, description } => self
                    .require_host(&state, conn_id)
                    .and_then(|_| self.apply_save_preset(&mut state, name, description)),
                ClientMsg::DeletePreset { preset_id } => self
                    .require_host(&state, conn_id)
                    .and_then(|_| self.apply_delete_preset(&mut state, &preset_id)),
                ClientMsg::StartGame => self.require_host(&state, conn_id).and_then(|_| {
                    let res = self.apply_start_game(&mut state);
                    if res.is_ok() {
                        wake_bots = true;
                    }
                    res
                }),
                ClientMsg::NextRound => self.require_host(&state, conn_id).and_then(|_| {
                    let res = self.apply_next_round(&mut state);
                    if res.is_ok() {
                        wake_bots = true;
                    }
                    res
                }),
                ClientMsg::ReturnToLobby => self
                    .require_host(&state, conn_id)
                    .and_then(|_| self.apply_return_to_lobby(&mut state)),
                ClientMsg::GameAction { action } => {
                    let res = self.handle_game_action(&mut state, conn_id, action);
                    if res.is_ok() && state.status == RoomStatus::Playing {
                        wake_bots = true;
                    }
                    res
                }
            };

            if let Err(message) = result {
                send_to_conn(&state, conn_id, ServerMsg::Error { message });
            }
        }

        if wake_bots {
            self.inner.bot_notify.notify_one();
        }
    }

    pub fn handle_host_command(&self, cmd: HostCommand) {
        let mut wake_bots = false;
        {
            let mut state = self.lock_state();
            let result = match cmd {
                HostCommand::StartGame => {
                    let res = self.apply_start_game(&mut state);
                    if res.is_ok() {
                        wake_bots = true;
                    }
                    res
                }
                HostCommand::NextRound => {
                    let res = self.apply_next_round(&mut state);
                    if res.is_ok() {
                        wake_bots = true;
                    }
                    res
                }
                HostCommand::ReturnToLobby => self.apply_return_to_lobby(&mut state),
                HostCommand::AddBot { name } => self.apply_add_bot(&mut state, name),
                HostCommand::RemoveBot { bot_id } => self.apply_remove_bot(&mut state, &bot_id),
                HostCommand::SelectGame { game_id } => self.apply_select_game(&mut state, &game_id),
                HostCommand::SelectVisualPack { game_id, pack_id } => {
                    self.apply_select_visual_pack(&mut state, &game_id, pack_id)
                }
                HostCommand::ReloadVisualPacks => self.apply_reload_visual_packs(&mut state),
                HostCommand::UpdateRules { rules } => self.apply_update_rules(&mut state, rules),
                HostCommand::ApplyPreset { preset_id } => self.apply_preset(&mut state, &preset_id),
                HostCommand::SavePreset { name, description } => {
                    self.apply_save_preset(&mut state, name, description)
                }
                HostCommand::DeletePreset { preset_id } => {
                    self.apply_delete_preset(&mut state, &preset_id)
                }
                HostCommand::KickPlayer { target_player_id } => {
                    self.apply_kick_player(&mut state, &target_player_id)
                }
                HostCommand::TransferHost { target_player_id } => {
                    self.apply_transfer_host(&mut state, &target_player_id)
                }
            };

            if let Err(err) = result {
                tracing::warn!(error = %err, "HostCommand rejected");
            }
        }

        if wake_bots {
            self.inner.bot_notify.notify_one();
        }
    }

    /// Runs the background bot pacing task until `shutdown_rx` becomes `true`.
    pub async fn run_bot_loop(&self, mut shutdown_rx: watch::Receiver<bool>) {
        let bot_delay = Duration::from_millis(self.inner.bot_delay_ms);
        let poll_interval = Duration::from_millis(self.inner.bot_delay_ms.clamp(25, 250));

        loop {
            if *shutdown_rx.borrow() {
                break;
            }

            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                _ = self.inner.bot_notify.notified() => {}
                _ = tokio::time::sleep(poll_interval) => {}
            }

            if *shutdown_rx.borrow() {
                break;
            }

            if !self.has_active_bot_match() {
                continue;
            }

            if !bot_delay.is_zero() {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    _ = tokio::time::sleep(bot_delay) => {}
                }
            }

            if *shutdown_rx.borrow() {
                break;
            }

            if self.step_one_bot() {
                self.inner.bot_notify.notify_one();
            }
        }
    }

    fn has_active_bot_match(&self) -> bool {
        let state = self.lock_state();
        state.status == RoomStatus::Playing
            && state.active_game.is_some()
            && state
                .participants
                .iter()
                .any(|p| p.is_bot && p.role == PlayerRole::Player)
    }

    fn step_one_bot(&self) -> bool {
        let mut state = self.lock_state();
        if state.status != RoomStatus::Playing {
            return false;
        }
        let bot_ids: Vec<PlayerId> = state
            .participants
            .iter()
            .filter(|p| p.is_bot && p.role == PlayerRole::Player)
            .map(|p| p.id.clone())
            .collect();
        if bot_ids.is_empty() {
            return false;
        }

        let mut acted_events = None;
        for bot_id in bot_ids {
            let seed = next_seed();
            let step_res = match state.active_game.as_mut() {
                Some(game) => game.step_bot(&bot_id, seed),
                None => return false,
            };
            match step_res {
                Ok(Some(events)) => {
                    acted_events = Some(events);
                    break;
                }
                Ok(None) => continue,
                Err(err) => {
                    tracing::warn!(bot_id = %bot_id, error = %err, "Bot action failed");
                }
            }
        }

        let Some(events) = acted_events else {
            return false;
        };

        self.commit_game_events(&mut state, events);
        true
    }

    fn handle_join(
        &self,
        state: &mut RoomState,
        conn_id: u64,
        name: String,
        avatar: AvatarId,
        session_token: Option<SessionToken>,
        as_tv: bool,
    ) -> Result<(), String> {
        if !matches!(
            state.connections.get(&conn_id).map(|c| &c.role),
            Some(ConnRole::Unjoined)
        ) {
            return Err("connection has already joined".to_owned());
        }

        if as_tv {
            if let Some(conn) = state.connections.get_mut(&conn_id) {
                conn.role = ConnRole::Tv;
            }
            let welcome = self.build_welcome(state, None, None, true);
            send_to_conn(state, conn_id, welcome);
            if let Some(game) = state.active_game.as_ref() {
                send_to_conn(
                    state,
                    conn_id,
                    ServerMsg::GameState {
                        game_id: game.game_id().to_owned(),
                        view: game.project_for_tv_json(),
                    },
                );
            }
            return Ok(());
        }

        // Attempt seamless session-token reconnection (never resending past PrivateReveal).
        if let Some(token) = session_token
            && let Some(pos) = state
                .participants
                .iter()
                .position(|p| !p.is_bot && p.session_token.as_ref() == Some(&token))
        {
            let old_conn_id = state.participants[pos].conn_id;
            if let Some(old_id) = old_conn_id
                && old_id != conn_id
                && let Some(old_conn) = state.connections.get_mut(&old_id)
            {
                old_conn.role = ConnRole::Unjoined;
            }

            state.participants[pos].conn_id = Some(conn_id);
            state.participants[pos].connected = true;
            let player_id = state.participants[pos].id.clone();
            let role = state.participants[pos].role;
            let player_name = state.participants[pos].name.clone();

            if !state
                .participants
                .iter()
                .any(|p| !p.is_bot && p.connected && p.is_host)
            {
                for p in &mut state.participants {
                    p.is_host = p.id == player_id;
                }
            }

            if let Some(conn) = state.connections.get_mut(&conn_id) {
                conn.role = ConnRole::Player(player_id.clone());
            }

            let welcome = self.build_welcome(state, Some(player_id.clone()), Some(token), false);
            send_to_conn(state, conn_id, welcome);
            if let Some(game) = state.active_game.as_ref() {
                let viewer = (role == PlayerRole::Player).then_some(&player_id);
                send_to_conn(
                    state,
                    conn_id,
                    ServerMsg::GameState {
                        game_id: game.game_id().to_owned(),
                        view: game.project_for_player_json(viewer),
                    },
                );
            }
            self.emit_public_event(state, format!("{player_name} reconnected."), SfxCue::Join);
            self.broadcast_room_updated(state);
            return Ok(());
        }

        // Fresh participant join.
        let clean_name = sanitize_name(&name, "Player");
        let max_players = self.game_seat_cap(&state.selected_game_id);
        let current_players = state
            .participants
            .iter()
            .filter(|p| p.role == PlayerRole::Player)
            .count();

        let role = if state.status == RoomStatus::Lobby && current_players < max_players {
            PlayerRole::Player
        } else {
            PlayerRole::Spectator
        };

        let has_connected_host = state
            .participants
            .iter()
            .any(|p| !p.is_bot && p.connected && p.is_host);
        let is_host = !has_connected_host;
        if is_host {
            for p in &mut state.participants {
                p.is_host = false;
            }
        }

        let player_id = PlayerId(format!("p-{}", &Uuid::new_v4().simple().to_string()[..8]));
        let session_token = SessionToken(Uuid::new_v4().to_string());
        let clamped_avatar = AvatarId(avatar.clamped().id);

        state.participants.push(Participant {
            id: player_id.clone(),
            name: clean_name.clone(),
            avatar: clamped_avatar,
            is_host,
            is_bot: false,
            connected: true,
            role,
            session_token: Some(session_token.clone()),
            conn_id: Some(conn_id),
        });

        if let Some(conn) = state.connections.get_mut(&conn_id) {
            conn.role = ConnRole::Player(player_id.clone());
        }

        let welcome = self.build_welcome(state, Some(player_id), Some(session_token), false);
        send_to_conn(state, conn_id, welcome);

        if let Some(game) = state.active_game.as_ref() {
            // Late joiners enter as spectators and receive strictly redacted None-viewer views.
            send_to_conn(
                state,
                conn_id,
                ServerMsg::GameState {
                    game_id: game.game_id().to_owned(),
                    view: game.project_for_player_json(None),
                },
            );
        }

        let join_summary = if role == PlayerRole::Spectator {
            format!("{clean_name} joined as a spectator.")
        } else {
            format!("{clean_name} joined the lobby.")
        };
        self.emit_public_event(state, join_summary, SfxCue::Join);
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn handle_update_profile(
        &self,
        state: &mut RoomState,
        conn_id: u64,
        name: String,
        avatar: AvatarId,
    ) -> Result<(), String> {
        let player_id = self.require_player(state, conn_id)?;
        let clean_name = sanitize_name(&name, "Player");
        let clamped_avatar = AvatarId(avatar.clamped().id);

        let Some(p) = state.participants.iter_mut().find(|p| p.id == player_id) else {
            return Err("player not found".to_owned());
        };
        p.name = clean_name;
        p.avatar = clamped_avatar;
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn handle_game_action(
        &self,
        state: &mut RoomState,
        conn_id: u64,
        action: serde_json::Value,
    ) -> Result<(), String> {
        let player_id = self.require_player(state, conn_id)?;
        let is_active_player = state
            .participants
            .iter()
            .any(|p| p.id == player_id && p.role == PlayerRole::Player && !p.is_bot);
        if !is_active_player {
            return Err("spectators cannot submit game actions".to_owned());
        }
        if state.status != RoomStatus::Playing {
            return Err("no match is currently in progress".to_owned());
        }
        let events = match state.active_game.as_mut() {
            Some(game) => game
                .apply_action_json(&player_id, action)
                .map_err(|err| err.to_string())?,
            None => return Err("no active game state".to_owned()),
        };

        self.commit_game_events(state, events);
        Ok(())
    }

    fn apply_transfer_host(
        &self,
        state: &mut RoomState,
        target_player_id: &PlayerId,
    ) -> Result<(), String> {
        let valid_target = state
            .participants
            .iter()
            .any(|p| &p.id == target_player_id && !p.is_bot && p.connected);
        if !valid_target {
            return Err("target must be a connected human player".to_owned());
        }
        let mut new_host_name = String::new();
        for p in &mut state.participants {
            let is_target = &p.id == target_player_id;
            p.is_host = is_target;
            if is_target {
                new_host_name = p.name.clone();
            }
        }
        self.emit_public_event(
            state,
            format!("{new_host_name} is now the host."),
            SfxCue::ButtonTap,
        );
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn apply_kick_player(
        &self,
        state: &mut RoomState,
        target_player_id: &PlayerId,
    ) -> Result<(), String> {
        let Some(pos) = state
            .participants
            .iter()
            .position(|p| &p.id == target_player_id)
        else {
            return Err("player not found".to_owned());
        };

        if state.status == RoomStatus::Playing && state.participants[pos].role == PlayerRole::Player
        {
            return Err(
                "cannot kick an active player during a match; use replace_with_bot instead"
                    .to_owned(),
            );
        }

        let removed = state.participants.remove(pos);
        if let Some(conn_id) = removed.conn_id {
            if let Some(conn) = state.connections.get_mut(&conn_id) {
                conn.role = ConnRole::Unjoined;
            }
            send_to_conn(
                state,
                conn_id,
                ServerMsg::Error {
                    message: "You were removed from the room by the host.".to_owned(),
                },
            );
        }

        if removed.is_host {
            reassign_host_if_other_connected(&mut state.participants);
        }

        self.emit_public_event(
            state,
            format!("{} was removed from the room.", removed.name),
            SfxCue::ButtonTap,
        );
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn apply_add_bot(&self, state: &mut RoomState, name: Option<String>) -> Result<(), String> {
        if state.status != RoomStatus::Lobby {
            return Err("bots can only be added in the lobby".to_owned());
        }
        let max_players = self.game_seat_cap(&state.selected_game_id);
        let player_count = state
            .participants
            .iter()
            .filter(|p| p.role == PlayerRole::Player)
            .count();
        if player_count >= max_players {
            return Err(format!("lobby is full ({max_players} players max)"));
        }

        let seq = state.next_bot_seq;
        state.next_bot_seq += 1;
        let bot_id = PlayerId(format!("bot-{seq}"));
        let bot_name = match name.as_deref() {
            Some(raw) if !raw.trim().is_empty() => sanitize_name(raw, &format!("Bot {seq}")),
            _ => pick_bot_name(&state.participants, seq),
        };
        let avatar = pick_unused_avatar(&state.participants, seq);

        state.participants.push(Participant {
            id: bot_id,
            name: bot_name.clone(),
            avatar,
            is_host: false,
            is_bot: true,
            connected: true,
            role: PlayerRole::Player,
            session_token: None,
            conn_id: None,
        });

        self.emit_public_event(
            state,
            format!("{bot_name} (Bot) joined the table."),
            SfxCue::Join,
        );
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn apply_remove_bot(&self, state: &mut RoomState, bot_id: &PlayerId) -> Result<(), String> {
        if state.status != RoomStatus::Lobby {
            return Err("bots can only be removed in the lobby".to_owned());
        }
        let Some(pos) = state
            .participants
            .iter()
            .position(|p| &p.id == bot_id && p.is_bot)
        else {
            return Err("bot not found".to_owned());
        };
        let removed = state.participants.remove(pos);
        self.emit_public_event(
            state,
            format!("{} (Bot) left the lobby.", removed.name),
            SfxCue::ButtonTap,
        );
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn apply_replace_with_bot(
        &self,
        state: &mut RoomState,
        target_player_id: &PlayerId,
    ) -> Result<(), String> {
        let Some(pos) = state
            .participants
            .iter()
            .position(|p| &p.id == target_player_id && !p.is_bot && p.role == PlayerRole::Player)
        else {
            return Err("target must be a human player seat".to_owned());
        };

        let old_conn_id = state.participants[pos].conn_id.take();
        let was_host = state.participants[pos].is_host;
        let old_name = state.participants[pos].name.clone();

        state.participants[pos].is_bot = true;
        state.participants[pos].is_host = false;
        state.participants[pos].connected = true;
        state.participants[pos].session_token = None;

        if let Some(conn_id) = old_conn_id {
            if let Some(conn) = state.connections.get_mut(&conn_id) {
                conn.role = ConnRole::Unjoined;
            }
            send_to_conn(
                state,
                conn_id,
                ServerMsg::Error {
                    message: "A bot took over your seat.".to_owned(),
                },
            );
        }

        if was_host {
            reassign_host_if_other_connected(&mut state.participants);
        }

        self.emit_public_event(
            state,
            format!("A bot took over {old_name}'s seat."),
            SfxCue::ButtonTap,
        );
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn apply_select_game(&self, state: &mut RoomState, game_id: &str) -> Result<(), String> {
        if state.status != RoomStatus::Lobby {
            return Err("game can only be changed in the lobby".to_owned());
        }
        let Some(game) = self.inner.registry.get(game_id) else {
            return Err(format!("unknown game '{game_id}'"));
        };
        let descriptor = game.descriptor();
        let target_max = descriptor.max_players.min(MAX_ROOM_SEATS);

        // Trim excess bots first when switching to a smaller-cap game.
        while state
            .participants
            .iter()
            .filter(|p| p.role == PlayerRole::Player)
            .count()
            > target_max
        {
            if let Some(bot_pos) = state
                .participants
                .iter()
                .rposition(|p| p.is_bot && p.role == PlayerRole::Player)
            {
                let removed = state.participants.remove(bot_pos);
                self.emit_public_event_no_tv(
                    state,
                    format!(
                        "{} (Bot) stepped out for {target_max}-player limit.",
                        removed.name
                    ),
                    SfxCue::ButtonTap,
                );
            } else {
                break;
            }
        }

        // Demote excess human players (preferring non-host from the back) to Spectator.
        while state
            .participants
            .iter()
            .filter(|p| p.role == PlayerRole::Player)
            .count()
            > target_max
        {
            let demote_pos = state
                .participants
                .iter()
                .rposition(|p| !p.is_bot && !p.is_host && p.role == PlayerRole::Player)
                .or_else(|| {
                    state
                        .participants
                        .iter()
                        .rposition(|p| !p.is_bot && p.role == PlayerRole::Player)
                });
            let Some(pos) = demote_pos else {
                break;
            };
            state.participants[pos].role = PlayerRole::Spectator;
            let name = state.participants[pos].name.clone();
            self.emit_public_event_no_tv(
                state,
                format!("{name} moved to Spectator ({target_max}-player limit)."),
                SfxCue::ButtonTap,
            );
        }

        // Promote waiting Spectators if switching to a larger-cap game.
        let mut player_count = state
            .participants
            .iter()
            .filter(|p| p.role == PlayerRole::Player)
            .count();
        for p in &mut state.participants {
            if p.role == PlayerRole::Spectator && player_count < target_max {
                p.role = PlayerRole::Player;
                player_count += 1;
            }
        }

        let all_presets = self.combined_presets(state);
        state.selected_game_id = descriptor.id.clone();
        state.active_rules = descriptor.default_rules.clone();
        state.active_preset_id =
            matching_preset_id(&state.selected_game_id, &state.active_rules, &all_presets);

        self.emit_public_event(
            state,
            format!("Selected {}.", descriptor.name),
            SfxCue::ButtonTap,
        );
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn apply_select_visual_pack(
        &self,
        state: &mut RoomState,
        game_id: &str,
        pack_id: Option<String>,
    ) -> Result<(), String> {
        if self.inner.registry.get(game_id).is_none() {
            return Err(format!("unknown game '{game_id}'"));
        }
        match pack_id.filter(|s| !s.trim().is_empty()) {
            None => {
                state.active_packs.remove(game_id);
                self.emit_public_event(
                    state,
                    format!("Reset {game_id} theme to default studio pack."),
                    SfxCue::ButtonTap,
                );
            }
            Some(pid) => {
                let Some(pack) = self.inner.packs.get_summary(&pid) else {
                    return Err(format!("visual pack '{pid}' not found"));
                };
                if let Some(target) = &pack.game_id
                    && target != game_id
                {
                    return Err(format!(
                        "visual pack '{}' targets '{target}', not '{game_id}'",
                        pack.name
                    ));
                }
                state.active_packs.insert(game_id.to_owned(), pid);
                self.emit_public_event(
                    state,
                    format!("Applied visual pack \"{}\" to {game_id}.", pack.name),
                    SfxCue::ButtonTap,
                );
            }
        }
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn apply_reload_visual_packs(&self, state: &mut RoomState) -> Result<(), String> {
        let summaries = self
            .inner
            .packs
            .reload(&self.inner.catalog)
            .map_err(|e| e.to_string())?;
        state
            .active_packs
            .retain(|_, pid| summaries.iter().any(|p| p.id == *pid));
        self.emit_public_event(
            state,
            format!("Reloaded {} visual pack(s).", summaries.len()),
            SfxCue::ButtonTap,
        );
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn apply_update_rules(
        &self,
        state: &mut RoomState,
        rules: BTreeMap<String, RuleValue>,
    ) -> Result<(), String> {
        if state.status != RoomStatus::Lobby {
            return Err("rules can only be changed in the lobby".to_owned());
        }
        let game = self
            .inner
            .registry
            .get(&state.selected_game_id)
            .ok_or_else(|| "selected game not found".to_owned())?;
        game.validate_rules(&rules)?;

        let all_presets = self.combined_presets(state);
        state.active_preset_id = matching_preset_id(&state.selected_game_id, &rules, &all_presets);
        state.active_rules = rules;
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn apply_preset(&self, state: &mut RoomState, preset_id: &str) -> Result<(), String> {
        if state.status != RoomStatus::Lobby {
            return Err("presets can only be applied in the lobby".to_owned());
        }
        let preset = self
            .find_any_preset(state, preset_id)
            .ok_or_else(|| format!("preset '{preset_id}' not found"))?;
        if preset.game_id != state.selected_game_id {
            return Err(format!(
                "preset '{}' is for game '{}', not '{}'",
                preset.name, preset.game_id, state.selected_game_id
            ));
        }
        let game = self
            .inner
            .registry
            .get(&state.selected_game_id)
            .ok_or_else(|| "selected game not found".to_owned())?;
        game.validate_rules(&preset.values)?;

        state.active_rules = preset.values;
        state.active_preset_id = Some(preset.id.clone());
        self.emit_public_event(
            state,
            format!("Applied preset \"{}\".", preset.name),
            SfxCue::ButtonTap,
        );
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn apply_save_preset(
        &self,
        state: &mut RoomState,
        name: String,
        description: String,
    ) -> Result<(), String> {
        let game = self
            .inner
            .registry
            .get(&state.selected_game_id)
            .ok_or_else(|| "selected game not found".to_owned())?;
        let rules = state.active_rules.clone();
        game.validate_rules(&rules)?;
        let created = state
            .presets
            .create_preset(&game.descriptor(), name, description, rules)
            .map_err(|err| err.to_string())?;
        state.active_preset_id = Some(created.id);
        self.emit_public_event(
            state,
            format!("Saved preset \"{}\".", created.name),
            SfxCue::ButtonTap,
        );
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn apply_delete_preset(&self, state: &mut RoomState, preset_id: &str) -> Result<(), String> {
        state
            .presets
            .delete_preset(preset_id, &self.inner.catalog)
            .map_err(|err| err.to_string())?;
        if state.active_preset_id.as_deref() == Some(preset_id) {
            state.active_preset_id = None;
        }
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn apply_start_game(&self, state: &mut RoomState) -> Result<(), String> {
        if state.status != RoomStatus::Lobby {
            return Err("match is already active".to_owned());
        }
        let game = self
            .inner
            .registry
            .get(&state.selected_game_id)
            .ok_or_else(|| "selected game not found".to_owned())?;
        let descriptor = game.descriptor();
        let max_players = descriptor.max_players.min(MAX_ROOM_SEATS);
        let players: Vec<PlayerInfo> = state
            .participants
            .iter()
            .filter(|p| p.role == PlayerRole::Player)
            .map(Participant::to_info)
            .collect();

        if players.len() < descriptor.min_players || players.len() > max_players {
            return Err(format!(
                "{} requires {}..={} players, currently {}",
                descriptor.name,
                descriptor.min_players,
                max_players,
                players.len()
            ));
        }

        let active_state = game.new_match(&players, &state.active_rules, next_seed())?;
        state.active_game = Some(active_state);
        state.status = RoomStatus::Playing;
        state.recent_events.clear();

        self.broadcast_room_updated(state);
        self.broadcast_game_states(state);
        self.emit_public_event(
            state,
            format!("{} started! Good luck!", descriptor.name),
            SfxCue::CardDeal,
        );
        self.publish_tv_snapshot(state);
        Ok(())
    }

    fn apply_next_round(&self, state: &mut RoomState) -> Result<(), String> {
        if state.status != RoomStatus::Playing {
            return Err("no match is currently in progress".to_owned());
        }
        let events = match state.active_game.as_mut() {
            Some(game) => game
                .start_next_round(next_seed())
                .map_err(|err| err.to_string())?,
            None => return Err("no active game state".to_owned()),
        };
        self.commit_game_events(state, events);
        Ok(())
    }

    fn apply_return_to_lobby(&self, state: &mut RoomState) -> Result<(), String> {
        if state.status == RoomStatus::Lobby {
            return Ok(());
        }
        state.active_game = None;
        state.status = RoomStatus::Lobby;

        let max_players = self.game_seat_cap(&state.selected_game_id);
        let mut player_count = state
            .participants
            .iter()
            .filter(|p| p.role == PlayerRole::Player)
            .count();

        // Promote waiting spectators into open player seats in join order.
        for p in &mut state.participants {
            if p.role == PlayerRole::Spectator && player_count < max_players {
                p.role = PlayerRole::Player;
                player_count += 1;
            }
        }

        self.emit_public_event(
            state,
            "Returned to the lobby.".to_owned(),
            SfxCue::ButtonTap,
        );
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn commit_game_events(&self, state: &mut RoomState, events: Vec<GameEvent>) {
        let match_over = state
            .active_game
            .as_ref()
            .is_some_and(|g| g.is_match_over());
        let status_changed = if match_over && state.status != RoomStatus::GameOver {
            state.status = RoomStatus::GameOver;
            true
        } else {
            false
        };

        if status_changed {
            self.broadcast_room_updated_no_tv(state);
        }
        self.broadcast_game_states(state);

        for event in events {
            if let Some(reveal) = event.private_reveal {
                self.send_private_reveal(state, reveal);
            }
            self.emit_public_event_no_tv(state, event.summary, event.sfx);
        }

        self.publish_tv_snapshot(state);
    }

    /// Delivers a `PrivateReveal` STRICTLY to the intended human recipient socket.
    /// Never broadcast to TV, spectators, bots, or any other player.
    fn send_private_reveal(&self, state: &RoomState, reveal: platform_core::PrivateRevealEvent) {
        let Some(recipient) = state
            .participants
            .iter()
            .find(|p| p.id == reveal.recipient && !p.is_bot)
        else {
            return;
        };
        let Some(conn_id) = recipient.conn_id else {
            return;
        };
        send_to_conn(
            state,
            conn_id,
            ServerMsg::PrivateReveal {
                title: reveal.title,
                subtitle: reveal.subtitle,
                cards: reveal.cards,
                reason: reveal.reason,
            },
        );
    }

    fn emit_public_event(&self, state: &mut RoomState, summary: String, sfx: SfxCue) {
        self.emit_public_event_no_tv(state, summary, sfx);
        self.publish_tv_snapshot(state);
    }

    fn emit_public_event_no_tv(&self, state: &mut RoomState, summary: String, sfx: SfxCue) {
        state.event_seq += 1;
        let entry = EventEntry {
            event_id: state.event_seq,
            summary: summary.clone(),
            sfx,
        };
        if state.recent_events.len() >= MAX_RECENT_EVENTS {
            state.recent_events.pop_front();
        }
        state.recent_events.push_back(entry);

        let _ = self.inner.sfx_tx.send(sfx);

        let msg = ServerMsg::EventFeed {
            event_id: state.event_seq,
            summary,
            sfx,
        };
        for conn in state.connections.values() {
            if !matches!(conn.role, ConnRole::Unjoined) {
                let _ = conn.tx.send(msg.clone());
            }
        }
    }

    fn broadcast_room_updated(&self, state: &RoomState) {
        self.broadcast_room_updated_no_tv(state);
        self.publish_tv_snapshot(state);
    }

    fn broadcast_room_updated_no_tv(&self, state: &RoomState) {
        let msg = ServerMsg::RoomUpdated {
            room: build_room_snapshot(&self.inner.room_code, state),
            presets: self.combined_presets(state),
            visual_packs: self.inner.packs.list_summaries(),
        };
        for conn in state.connections.values() {
            if !matches!(conn.role, ConnRole::Unjoined) {
                let _ = conn.tx.send(msg.clone());
            }
        }
    }

    fn broadcast_game_states(&self, state: &RoomState) {
        let Some(game) = state.active_game.as_ref() else {
            return;
        };
        let game_id = game.game_id().to_owned();
        let tv_view = game.project_for_tv_json();
        let spectator_view = game.project_for_player_json(None);

        for conn in state.connections.values() {
            match &conn.role {
                ConnRole::Unjoined => {}
                ConnRole::Tv => {
                    let _ = conn.tx.send(ServerMsg::GameState {
                        game_id: game_id.clone(),
                        view: tv_view.clone(),
                    });
                }
                ConnRole::Player(player_id) => {
                    let is_active = state
                        .participants
                        .iter()
                        .any(|p| &p.id == player_id && p.role == PlayerRole::Player);
                    let view = if is_active {
                        game.project_for_player_json(Some(player_id))
                    } else {
                        spectator_view.clone()
                    };
                    let _ = conn.tx.send(ServerMsg::GameState {
                        game_id: game_id.clone(),
                        view,
                    });
                }
            }
        }
    }

    fn publish_tv_snapshot(&self, state: &RoomState) {
        let visual_packs = self.inner.packs.list_summaries();
        let active_pack = state
            .active_packs
            .get(&state.selected_game_id)
            .and_then(|pid| visual_packs.iter().find(|p| &p.id == pid).cloned());
        let snapshot = TvSnapshot {
            host_urls: self.inner.host_urls.clone(),
            mdns_url: self.inner.mdns_url.clone(),
            primary_join_url: self.inner.primary_join_url.clone(),
            qr_svg: self.inner.qr_svg.clone(),
            room: build_room_snapshot(&self.inner.room_code, state),
            game_catalog: self.inner.catalog.clone(),
            presets: self.combined_presets(state),
            visual_packs,
            active_pack,
            active_game_view: state.active_game.as_ref().map(|g| g.project_for_tv_json()),
            table_scene: state.active_game.as_ref().map(|g| g.project_table_scene()),
            recent_events: state.recent_events.iter().cloned().collect(),
        };
        self.inner.tv_tx.send_replace(snapshot);
    }

    fn build_welcome(
        &self,
        state: &RoomState,
        player_id: Option<PlayerId>,
        session_token: Option<SessionToken>,
        is_tv: bool,
    ) -> ServerMsg {
        ServerMsg::Welcome {
            player_id,
            session_token,
            is_tv,
            host_urls: self.inner.host_urls.clone(),
            mdns_url: self.inner.mdns_url.clone(),
            qr_svg: self.inner.qr_svg.clone(),
            room: build_room_snapshot(&self.inner.room_code, state),
            game_catalog: self.inner.catalog.clone(),
            presets: self.combined_presets(state),
            visual_packs: self.inner.packs.list_summaries(),
        }
    }

    fn require_player(&self, state: &RoomState, conn_id: u64) -> Result<PlayerId, String> {
        match state.connections.get(&conn_id).map(|c| &c.role) {
            Some(ConnRole::Player(id)) => Ok(id.clone()),
            _ => Err("join the room as a player first".to_owned()),
        }
    }

    fn require_host(&self, state: &RoomState, conn_id: u64) -> Result<PlayerId, String> {
        let player_id = self.require_player(state, conn_id)?;
        let is_host = state
            .participants
            .iter()
            .any(|p| p.id == player_id && !p.is_bot && p.is_host);
        if is_host {
            Ok(player_id)
        } else {
            Err("only the host can perform this action".to_owned())
        }
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, RoomState> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn send_to_conn(state: &RoomState, conn_id: u64, msg: ServerMsg) {
    if let Some(conn) = state.connections.get(&conn_id) {
        let _ = conn.tx.send(msg);
    }
}

fn build_room_snapshot(room_code: &RoomCode, state: &RoomState) -> RoomSnapshot {
    let players = state
        .participants
        .iter()
        .filter(|p| p.role == PlayerRole::Player)
        .map(Participant::to_info)
        .collect();
    let spectators = state
        .participants
        .iter()
        .filter(|p| p.role == PlayerRole::Spectator)
        .map(Participant::to_info)
        .collect();
    RoomSnapshot {
        room_code: room_code.clone(),
        status: state.status,
        selected_game_id: state.selected_game_id.clone(),
        active_rules: state.active_rules.clone(),
        active_preset_id: state.active_preset_id.clone(),
        active_packs: state.active_packs.clone(),
        max_seats: MAX_ROOM_SEATS,
        players,
        spectators,
    }
}

fn reassign_host_if_other_connected(participants: &mut [Participant]) {
    let next_host_idx = participants
        .iter()
        .position(|p| !p.is_bot && p.connected && p.role == PlayerRole::Player)
        .or_else(|| participants.iter().position(|p| !p.is_bot && p.connected));

    if let Some(idx) = next_host_idx {
        for (i, p) in participants.iter_mut().enumerate() {
            p.is_host = i == idx;
        }
    }
}

fn matching_preset_id(
    game_id: &str,
    rules: &BTreeMap<String, RuleValue>,
    presets: &[RulePreset],
) -> Option<String> {
    presets
        .iter()
        .find(|p| p.game_id == game_id && &p.values == rules)
        .map(|p| p.id.clone())
}

fn sanitize_name(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME_CHARS)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn pick_bot_name(participants: &[Participant], seq: u64) -> String {
    for candidate in BOT_NAMES {
        let taken = participants
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(candidate));
        if !taken {
            return candidate.to_owned();
        }
    }
    format!("Bot {seq}")
}

fn pick_unused_avatar(participants: &[Participant], seq: u64) -> AvatarId {
    for id in 0..8u8 {
        if !participants.iter().any(|p| p.avatar.0 == id) {
            return AvatarId(id);
        }
    }
    AvatarId((seq % 8) as u8)
}

fn next_seed() -> u64 {
    OsRng.next_u64()
}

/// Generates a random 4-letter uppercase room code (omitting ambiguous `I` and `O`).
pub fn generate_room_code(override_code: Option<&str>) -> RoomCode {
    if let Some(raw) = override_code {
        let cleaned: String = raw
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_uppercase())
            .take(8)
            .collect();
        if !cleaned.is_empty() {
            return RoomCode(cleaned);
        }
    }

    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    let mut code = String::with_capacity(4);
    for _ in 0..4 {
        let idx = (OsRng.next_u64() as usize) % ALPHABET.len();
        code.push(ALPHABET[idx] as char);
    }
    RoomCode(code)
}
