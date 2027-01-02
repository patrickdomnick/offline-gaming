use crate::packs::{PackError, PackStore};
use crate::presets::{PresetError, PresetStore};
use crate::registry::GameRegistry;
use platform_core::{
    AvatarId, ClientMsg, EventEntry, GameDescriptor, GameEvent, HostCommand, MAX_ROOM_SEATS,
    PlayerAvatar, PlayerId, PlayerInfo, PlayerPresence, PlayerRole, PresenceActivity, RoomCode,
    RoomSnapshot, RoomStatus, RulePreset, RuleValue, SceneAnimationHint, ServerMsg, SessionToken,
    SfxCue, TableSceneSpec, TvSnapshot, VisualPackSummary,
};
use rand::TryRng;
use rand::rngs::SysRng;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::sync::{Notify, broadcast, mpsc, watch};
use uuid::Uuid;

/// Hard upload limit for player avatar selfie photos (256 KiB).
pub const MAX_AVATAR_PHOTO_BYTES: usize = 256 * 1024;

/// Validated in-memory selfie photo stored per room for a player avatar.
#[derive(Debug, Clone)]
pub struct AvatarPhoto {
    pub bytes: Vec<u8>,
    pub content_type: &'static str,
}

pub type AvatarPhotoMap = Arc<RwLock<HashMap<PlayerId, AvatarPhoto>>>;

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
    peer_ip: Option<IpAddr>,
}

struct Participant {
    id: PlayerId,
    name: String,
    avatar: AvatarId,
    avatar_profile: PlayerAvatar,
    is_host: bool,
    is_bot: bool,
    connected: bool,
    role: PlayerRole,
    session_token: Option<SessionToken>,
    conn_id: Option<u64>,
    known_ips: Vec<IpAddr>,
}

impl Participant {
    fn to_info(&self) -> PlayerInfo {
        PlayerInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            avatar: self.avatar,
            avatar_profile: self.avatar_profile.clone(),
            is_host: self.is_host,
            is_bot: self.is_bot,
            connected: self.connected,
            role: self.role,
        }
    }
}

struct RoomState {
    status: RoomStatus,
    selected_game_id: Option<String>,
    active_rules: BTreeMap<String, RuleValue>,
    active_preset_id: Option<String>,
    active_packs: BTreeMap<String, String>,
    participants: Vec<Participant>,
    connections: HashMap<u64, ConnectionEntry>,
    next_conn_id: u64,
    next_bot_seq: u64,
    next_avatar_photo_seq: u64,
    event_seq: u64,
    last_anim_seq: u64,
    last_anim_hints: Vec<SceneAnimationHint>,
    last_move_summary: Option<String>,
    recent_events: VecDeque<EventEntry>,
    active_game: Option<Box<dyn crate::registry::DynGameState>>,
    presets: PresetStore,
    presence: BTreeMap<PlayerId, PlayerPresence>,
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
    avatar_photos: AvatarPhotoMap,
    tv_tx: watch::Sender<TvSnapshot>,
    presence_tx: watch::Sender<BTreeMap<PlayerId, PlayerPresence>>,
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
        let mut combined_presets = init.presets.all_presets(&catalog);
        combined_presets.extend(init.packs.bundled_presets());

        let room_state = RoomState {
            status: RoomStatus::Lobby,
            selected_game_id: None,
            active_rules: BTreeMap::new(),
            active_preset_id: None,
            active_packs: BTreeMap::new(),
            participants: Vec::new(),
            connections: HashMap::new(),
            next_conn_id: 1,
            next_bot_seq: 1,
            next_avatar_photo_seq: 1,
            event_seq: 0,
            last_anim_seq: 0,
            last_anim_hints: Vec::new(),
            last_move_summary: None,
            recent_events: VecDeque::with_capacity(MAX_RECENT_EVENTS),
            active_game: None,
            presets: init.presets,
            presence: BTreeMap::new(),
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
        let (presence_tx, _presence_rx) = watch::channel(BTreeMap::new());
        let (sfx_tx, sfx_rx) = broadcast::channel(64);
        let avatar_photos: AvatarPhotoMap = Arc::new(RwLock::new(HashMap::new()));

        let controller = Self {
            inner: Arc::new(RoomControllerInner {
                state: Mutex::new(room_state),
                avatar_photos,
                tv_tx,
                presence_tx,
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

    pub fn avatar_photos_handle(&self) -> AvatarPhotoMap {
        Arc::clone(&self.inner.avatar_photos)
    }

    pub fn read_avatar_photo(&self, player_id: &PlayerId) -> Option<(Vec<u8>, &'static str)> {
        let map = self
            .inner
            .avatar_photos
            .read()
            .unwrap_or_else(|p| p.into_inner());
        map.get(player_id)
            .map(|p| (p.bytes.clone(), p.content_type))
    }

    pub fn set_avatar_photo_by_token(
        &self,
        token: &str,
        bytes: Vec<u8>,
    ) -> Result<String, (axum::http::StatusCode, String)> {
        if token.trim().is_empty() {
            return Err((
                axum::http::StatusCode::UNAUTHORIZED,
                "missing X-Session-Token header".to_owned(),
            ));
        }
        if bytes.is_empty() {
            return Err((
                axum::http::StatusCode::BAD_REQUEST,
                "empty image upload".to_owned(),
            ));
        }
        if bytes.len() > MAX_AVATAR_PHOTO_BYTES {
            return Err((
                axum::http::StatusCode::PAYLOAD_TOO_LARGE,
                format!("avatar photo exceeds {MAX_AVATAR_PHOTO_BYTES} bytes limit"),
            ));
        }
        let Some(content_type) = detect_avatar_image_mime(&bytes) else {
            return Err((
                axum::http::StatusCode::BAD_REQUEST,
                "avatar photo must be a valid PNG, JPEG, or WebP image".to_owned(),
            ));
        };

        let mut state = self.lock_state();
        let Some(pos) = state.participants.iter().position(|p| {
            !p.is_bot
                && p.session_token
                    .as_ref()
                    .is_some_and(|t| t.as_str() == token)
        }) else {
            return Err((
                axum::http::StatusCode::FORBIDDEN,
                "invalid session token".to_owned(),
            ));
        };

        let player_id = state.participants[pos].id.clone();
        let seq = state.next_avatar_photo_seq;
        state.next_avatar_photo_seq += 1;
        let photo_url = format!("/api/avatars/{}?v={seq}", player_id.as_str());

        {
            let mut map = self
                .inner
                .avatar_photos
                .write()
                .unwrap_or_else(|p| p.into_inner());
            map.insert(
                player_id,
                AvatarPhoto {
                    bytes,
                    content_type,
                },
            );
        }

        state.participants[pos].avatar_profile.photo_url = Some(photo_url.clone());
        self.broadcast_room_updated(&state);
        Ok(photo_url)
    }

    pub fn clear_avatar_photo_by_token(
        &self,
        token: &str,
    ) -> Result<(), (axum::http::StatusCode, String)> {
        if token.trim().is_empty() {
            return Err((
                axum::http::StatusCode::UNAUTHORIZED,
                "missing X-Session-Token header".to_owned(),
            ));
        }
        let mut state = self.lock_state();
        let Some(pos) = state.participants.iter().position(|p| {
            !p.is_bot
                && p.session_token
                    .as_ref()
                    .is_some_and(|t| t.as_str() == token)
        }) else {
            return Err((
                axum::http::StatusCode::FORBIDDEN,
                "invalid session token".to_owned(),
            ));
        };

        let player_id = state.participants[pos].id.clone();
        {
            let mut map = self
                .inner
                .avatar_photos
                .write()
                .unwrap_or_else(|p| p.into_inner());
            map.remove(&player_id);
        }
        state.participants[pos].avatar_profile.photo_url = None;
        self.broadcast_room_updated(&state);
        Ok(())
    }

    fn remove_avatar_photo(&self, player_id: &PlayerId) {
        let mut map = self
            .inner
            .avatar_photos
            .write()
            .unwrap_or_else(|p| p.into_inner());
        map.remove(player_id);
    }

    fn game_seat_cap(&self, game_id: Option<&str>) -> usize {
        let Some(game_id) = game_id else {
            return MAX_ROOM_SEATS;
        };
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
        self.register_connection_with_ip(None)
    }

    pub fn register_connection_with_ip(
        &self,
        peer_ip: Option<IpAddr>,
    ) -> (u64, mpsc::UnboundedReceiver<ServerMsg>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut state = self.lock_state();
        let conn_id = state.next_conn_id;
        state.next_conn_id += 1;
        state.connections.insert(
            conn_id,
            ConnectionEntry {
                tx,
                role: ConnRole::Unjoined,
                peer_ip: peer_ip.map(|ip| ip.to_canonical()),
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
            let remaining_conn_id = state.connections.iter().find_map(|(&cid, c)| {
                matches!(&c.role, ConnRole::Player(pid) if pid == &player_id).then_some(cid)
            });
            let mut changed = false;
            let mut was_host = false;
            if let Some(p) = state.participants.iter_mut().find(|p| p.id == player_id) {
                if let Some(other_cid) = remaining_conn_id {
                    if p.conn_id == Some(conn_id) {
                        p.conn_id = Some(other_cid);
                    }
                    p.connected = true;
                } else if p.conn_id == Some(conn_id) {
                    p.conn_id = None;
                    p.connected = false;
                    was_host = p.is_host;
                    changed = true;
                }
            }
            if changed {
                state.presence.remove(&player_id);
                self.publish_presence(&state);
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
                    avatar_profile,
                    session_token,
                    as_tv,
                } => self.handle_join(
                    &mut state,
                    conn_id,
                    name,
                    avatar,
                    avatar_profile,
                    session_token,
                    as_tv,
                ),
                ClientMsg::Resume { session_token } => {
                    self.handle_resume(&mut state, conn_id, session_token)
                }
                ClientMsg::UpdateProfile {
                    name,
                    avatar,
                    avatar_profile,
                } => self.handle_update_profile(&mut state, conn_id, name, avatar, avatar_profile),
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
                ClientMsg::CombinePlayers {
                    primary_player_id,
                    secondary_player_id,
                } => self.require_host(&state, conn_id).and_then(|_| {
                    self.apply_combine_players(&mut state, &primary_player_id, &secondary_player_id)
                }),
                ClientMsg::SelectGame { game_id } => self
                    .require_host(&state, conn_id)
                    .and_then(|_| self.apply_select_game(&mut state, &game_id)),
                ClientMsg::ClearSelectedGame => self
                    .require_host(&state, conn_id)
                    .and_then(|_| self.apply_clear_selected_game(&mut state)),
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
                ClientMsg::Presence { presence } => {
                    self.handle_presence(&mut state, conn_id, presence);
                    Ok(())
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
                HostCommand::ClearSelectedGame => self.apply_clear_selected_game(&mut state),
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
                HostCommand::ReplaceWithBot { target_player_id } => {
                    let res = self.apply_replace_with_bot(&mut state, &target_player_id);
                    if res.is_ok() && state.status == RoomStatus::Playing {
                        wake_bots = true;
                    }
                    res
                }
                HostCommand::CombinePlayers {
                    primary_player_id,
                    secondary_player_id,
                } => {
                    self.apply_combine_players(&mut state, &primary_player_id, &secondary_player_id)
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
                if self.inner.bot_delay_ms >= 200 {
                    // Split bot pacing into a subtle diegetic thinking posture beat before commit.
                    let first_half = bot_delay / 2;
                    let second_half = bot_delay - first_half;
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() {
                                break;
                            }
                        }
                        _ = tokio::time::sleep(first_half) => {}
                    }
                    if *shutdown_rx.borrow() {
                        break;
                    }
                    self.emit_bot_thinking_presence();
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() {
                                break;
                            }
                        }
                        _ = tokio::time::sleep(second_half) => {}
                    }
                } else {
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() {
                                break;
                            }
                        }
                        _ = tokio::time::sleep(bot_delay) => {}
                    }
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

    pub fn subscribe_presence(&self) -> watch::Receiver<BTreeMap<PlayerId, PlayerPresence>> {
        self.inner.presence_tx.subscribe()
    }

    fn handle_presence(&self, state: &mut RoomState, conn_id: u64, mut presence: PlayerPresence) {
        let Some(player_id) = state.connections.get(&conn_id).and_then(|c| match &c.role {
            ConnRole::Player(pid) => Some(pid.clone()),
            _ => None,
        }) else {
            return;
        };
        let valid_player = state.participants.iter().any(|p| p.id == player_id);
        if !valid_player {
            return;
        }
        // Sanitize bounds & drop bogus target IDs.
        presence.focused_card_index = presence.focused_card_index.filter(|&i| i < 32);
        presence.peeking_slot = presence.peeking_slot.filter(|&i| i < 32);
        presence.aiming_slot = presence.aiming_slot.filter(|&i| i < 32);
        if let Some(target_id) = presence.aiming_player_id.as_ref()
            && !state.participants.iter().any(|p| &p.id == target_id)
        {
            presence.aiming_player_id = None;
        }

        if presence.activity == PresenceActivity::Idle {
            if state.presence.remove(&player_id).is_some() {
                self.publish_presence(state);
            }
        } else {
            state.presence.insert(player_id, presence);
            self.publish_presence(state);
        }
    }

    fn emit_bot_thinking_presence(&self) {
        let mut state = self.lock_state();
        if state.status != RoomStatus::Playing {
            return;
        }
        let Some(game) = state.active_game.as_ref() else {
            return;
        };
        let scene = game.project_table_scene();
        let Some(active_id) = scene.current_player_id else {
            return;
        };
        let is_bot = state
            .participants
            .iter()
            .any(|p| p.id == active_id && p.is_bot && p.role == PlayerRole::Player);
        if !is_bot {
            return;
        }
        let seat_card_count = scene
            .seats
            .iter()
            .find(|s| s.player_id == active_id)
            .map(|s| s.cards.len())
            .unwrap_or(0);
        let focused_card_index =
            (seat_card_count > 0).then(|| (next_seed() as usize) % seat_card_count);
        let aiming_player_id = scene.secondary_player_id.filter(|id| id != &active_id);
        let activity = if aiming_player_id.is_some() {
            PresenceActivity::AimingTarget
        } else if focused_card_index.is_some() {
            PresenceActivity::BrowsingHand
        } else {
            PresenceActivity::DecidingAction
        };
        state.presence.insert(
            active_id,
            PlayerPresence {
                activity,
                focused_card_index,
                peeking_slot: None,
                aiming_player_id,
                aiming_slot: None,
                updated_ms: 0,
            },
        );
        self.publish_presence(&state);
    }

    fn publish_presence(&self, state: &RoomState) {
        let snapshot = state.presence.clone();
        let _ = self.inner.presence_tx.send(snapshot.clone());
        let msg = ServerMsg::PresenceUpdate { states: snapshot };
        for conn in state.connections.values() {
            if matches!(conn.role, ConnRole::Tv) {
                let _ = conn.tx.send(msg.clone());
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

    fn rebind_participant_seat(
        &self,
        state: &mut RoomState,
        conn_id: u64,
        pos: usize,
    ) -> Result<(), String> {
        let peer_ip = state.connections.get(&conn_id).and_then(|c| c.peer_ip);
        let was_disconnected = !state.participants[pos].connected;

        let (player_id, role, player_name, token) = {
            let p = &mut state.participants[pos];
            remember_ip(&mut p.known_ips, peer_ip);
            p.conn_id = Some(conn_id);
            p.connected = true;
            let token = p
                .session_token
                .get_or_insert_with(|| SessionToken(Uuid::new_v4().to_string()))
                .clone();
            (p.id.clone(), p.role, p.name.clone(), token)
        };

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
                    table_scene: None,
                },
            );
        }
        if was_disconnected {
            self.emit_public_event(state, format!("{player_name} reconnected."), SfxCue::Join);
        }
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn handle_resume(
        &self,
        state: &mut RoomState,
        conn_id: u64,
        session_token: Option<SessionToken>,
    ) -> Result<(), String> {
        let Some((role, peer_ip)) = state
            .connections
            .get(&conn_id)
            .map(|c| (c.role.clone(), c.peer_ip))
        else {
            return Ok(());
        };

        if let ConnRole::Player(existing_pid) = role {
            if let Some(pos) = state
                .participants
                .iter()
                .position(|p| !p.is_bot && p.id == existing_pid)
            {
                return self.rebind_participant_seat(state, conn_id, pos);
            }
            send_to_conn(state, conn_id, ServerMsg::ResumeDenied);
            return Ok(());
        }

        if let Some(token) = session_token
            && let Some(pos) = state
                .participants
                .iter()
                .position(|p| !p.is_bot && p.session_token.as_ref() == Some(&token))
        {
            return self.rebind_participant_seat(state, conn_id, pos);
        }

        if let Some(pos) = find_participant_by_ip(&state.participants, peer_ip) {
            return self.rebind_participant_seat(state, conn_id, pos);
        }

        send_to_conn(state, conn_id, ServerMsg::ResumeDenied);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_join(
        &self,
        state: &mut RoomState,
        conn_id: u64,
        name: String,
        avatar: AvatarId,
        avatar_profile: Option<PlayerAvatar>,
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
                let stamped = stamp_table_scene(state, game.project_table_scene());
                send_to_conn(
                    state,
                    conn_id,
                    ServerMsg::GameState {
                        game_id: game.game_id().to_owned(),
                        view: game.project_for_tv_json(),
                        table_scene: Some(Box::new(stamped)),
                    },
                );
            }
            return Ok(());
        }

        let peer_ip = state.connections.get(&conn_id).and_then(|c| c.peer_ip);

        // Attempt seamless session-token reconnection (never resending past PrivateReveal).
        if let Some(token) = session_token
            && let Some(pos) = state
                .participants
                .iter()
                .position(|p| !p.is_bot && p.session_token.as_ref() == Some(&token))
        {
            return self.rebind_participant_seat(state, conn_id, pos);
        }

        // Remember non-loopback LAN device IP so a fresh tab/browser reconnects to its seat.
        if let Some(pos) = find_participant_by_ip(&state.participants, peer_ip) {
            return self.rebind_participant_seat(state, conn_id, pos);
        }

        // Fresh participant join.
        let clean_name = ensure_unique_name(&state.participants, &sanitize_name(&name, "Player"));
        let max_players = self.game_seat_cap(state.selected_game_id.as_deref());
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
        let sanitized_profile = avatar_profile
            .map(|p| p.sanitized(clamped_avatar))
            .unwrap_or_else(|| PlayerAvatar::from_avatar_id(clamped_avatar));
        let mut known_ips = Vec::new();
        remember_ip(&mut known_ips, peer_ip);

        state.participants.push(Participant {
            id: player_id.clone(),
            name: clean_name.clone(),
            avatar: clamped_avatar,
            avatar_profile: sanitized_profile,
            is_host,
            is_bot: false,
            connected: true,
            role,
            session_token: Some(session_token.clone()),
            conn_id: Some(conn_id),
            known_ips,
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
                    table_scene: None,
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
        avatar_profile: Option<PlayerAvatar>,
    ) -> Result<(), String> {
        let player_id = self.require_player(state, conn_id)?;
        let clean_name = sanitize_name(&name, "Player");
        let clamped_avatar = AvatarId(avatar.clamped().id);

        let Some(p) = state.participants.iter_mut().find(|p| p.id == player_id) else {
            return Err("player not found".to_owned());
        };
        let existing_photo_url = p.avatar_profile.photo_url.clone();
        p.name = clean_name;
        p.avatar = clamped_avatar;
        let mut next_profile = avatar_profile
            .map(|prof| prof.sanitized(clamped_avatar))
            .unwrap_or_else(|| {
                let mut current = p.avatar_profile.clone();
                current.base_color = clamped_avatar.clamped().color_hex.to_owned();
                current
            });
        // Preserve server-owned photo URL across profile edits.
        next_profile.photo_url = existing_photo_url;
        p.avatar_profile = next_profile;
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
        if state.presence.remove(&player_id).is_some() {
            self.publish_presence(state);
        }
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
        self.remove_avatar_photo(&removed.id);
        let removed_cids: Vec<u64> = state
            .connections
            .iter()
            .filter_map(|(&cid, c)| {
                matches!(&c.role, ConnRole::Player(pid) if pid == &removed.id).then_some(cid)
            })
            .collect();
        for cid in removed_cids {
            if let Some(conn) = state.connections.get_mut(&cid) {
                conn.role = ConnRole::Unjoined;
            }
            send_to_conn(
                state,
                cid,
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
        let max_players = self.game_seat_cap(state.selected_game_id.as_deref());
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
            avatar_profile: PlayerAvatar::from_avatar_id(avatar),
            is_host: false,
            is_bot: true,
            connected: true,
            role: PlayerRole::Player,
            session_token: None,
            conn_id: None,
            known_ips: Vec::new(),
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

        state.participants[pos].conn_id = None;
        let was_host = state.participants[pos].is_host;
        let old_name = state.participants[pos].name.clone();
        let target_id = state.participants[pos].id.clone();
        self.remove_avatar_photo(&target_id);

        state.participants[pos].avatar_profile.photo_url = None;
        state.participants[pos].is_bot = true;
        state.participants[pos].is_host = false;
        state.participants[pos].connected = true;
        state.participants[pos].session_token = None;
        state.participants[pos].known_ips.clear();

        let detached_cids: Vec<u64> = state
            .connections
            .iter()
            .filter_map(|(&cid, c)| {
                matches!(&c.role, ConnRole::Player(pid) if pid == &target_id).then_some(cid)
            })
            .collect();
        for conn_id in detached_cids {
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

    fn apply_combine_players(
        &self,
        state: &mut RoomState,
        primary_player_id: &PlayerId,
        secondary_player_id: &PlayerId,
    ) -> Result<(), String> {
        if state.status != RoomStatus::Lobby {
            return Err("players can only be combined in the lobby".to_owned());
        }
        if primary_player_id == secondary_player_id {
            return Err("select two different players to combine".to_owned());
        }
        let Some(prim_orig_pos) = state
            .participants
            .iter()
            .position(|p| &p.id == primary_player_id)
        else {
            return Err("primary player not found".to_owned());
        };
        let Some(sec_pos) = state
            .participants
            .iter()
            .position(|p| &p.id == secondary_player_id)
        else {
            return Err("secondary player not found".to_owned());
        };

        let secondary = state.participants.remove(sec_pos);
        let prim_pos = if sec_pos < prim_orig_pos {
            prim_orig_pos - 1
        } else {
            prim_orig_pos
        };

        // Re-bind all live WebSocket connections belonging to secondary onto primary's seat.
        let rebound_cids: Vec<u64> = state
            .connections
            .iter()
            .filter_map(|(&cid, c)| {
                matches!(&c.role, ConnRole::Player(pid) if pid == &secondary.id).then_some(cid)
            })
            .collect();
        for &cid in &rebound_cids {
            if let Some(conn) = state.connections.get_mut(&cid) {
                conn.role = ConnRole::Player(primary_player_id.clone());
            }
        }

        // Transfer avatar photo if primary doesn't already have one.
        let prim_has_photo = state.participants[prim_pos]
            .avatar_profile
            .photo_url
            .is_some();
        let mut transferred_photo_url: Option<String> = None;
        {
            let mut map = self
                .inner
                .avatar_photos
                .write()
                .unwrap_or_else(|p| p.into_inner());
            if let Some(photo) = map.remove(&secondary.id)
                && !prim_has_photo
            {
                let seq = state.next_avatar_photo_seq;
                state.next_avatar_photo_seq += 1;
                map.insert(primary_player_id.clone(), photo);
                transferred_photo_url = Some(format!(
                    "/api/avatars/{}?v={seq}",
                    primary_player_id.as_str()
                ));
            }
        }

        let sec_name = secondary.name.clone();
        let (prim_name_after, prim_token_after) = {
            let primary = &mut state.participants[prim_pos];
            let old_prim_name = primary.name.clone();
            let same_name = old_prim_name.eq_ignore_ascii_case(&sec_name);
            let already_contains = old_prim_name
                .to_ascii_lowercase()
                .contains(&sec_name.to_ascii_lowercase());
            if !same_name && !already_contains {
                let merged = format!("{old_prim_name} & {sec_name}");
                primary.name = sanitize_name(&merged, &old_prim_name);
            }
            primary.connected = primary.connected || secondary.connected;
            primary.is_host = primary.is_host || secondary.is_host;
            primary.is_bot = primary.is_bot && secondary.is_bot;
            if primary.session_token.is_none() {
                primary.session_token = secondary.session_token;
            }
            if primary.conn_id.is_none() {
                primary.conn_id = secondary.conn_id.or_else(|| rebound_cids.first().copied());
            }
            for ip in secondary.known_ips {
                remember_ip(&mut primary.known_ips, Some(ip));
            }
            if let Some(url) = transferred_photo_url {
                primary.avatar_profile.photo_url = Some(url);
            }
            if primary.role != PlayerRole::Player && secondary.role == PlayerRole::Player {
                primary.role = PlayerRole::Player;
            }
            (primary.name.clone(), primary.session_token.clone())
        };

        // Update any rebound phones with a Welcome for their merged seat.
        if !rebound_cids.is_empty() {
            let welcome = self.build_welcome(
                state,
                Some(primary_player_id.clone()),
                prim_token_after,
                false,
            );
            for cid in rebound_cids {
                send_to_conn(state, cid, welcome.clone());
            }
        }

        self.emit_public_event(
            state,
            format!("Combined {sec_name} into {prim_name_after}."),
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
        state.selected_game_id = Some(descriptor.id.clone());
        state.active_rules = descriptor.default_rules.clone();
        state.active_preset_id =
            matching_preset_id(&descriptor.id, &state.active_rules, &all_presets);

        self.emit_public_event(
            state,
            format!("Selected {}.", descriptor.name),
            SfxCue::ButtonTap,
        );
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn apply_clear_selected_game(&self, state: &mut RoomState) -> Result<(), String> {
        if state.status != RoomStatus::Lobby {
            return Err("game can only be cleared in the lobby".to_owned());
        }
        state.selected_game_id = None;
        state.active_rules.clear();
        state.active_preset_id = None;

        // Promote spectators back into open seats up to MAX_ROOM_SEATS.
        let mut player_count = state
            .participants
            .iter()
            .filter(|p| p.role == PlayerRole::Player)
            .count();
        for p in &mut state.participants {
            if p.role == PlayerRole::Spectator && player_count < MAX_ROOM_SEATS {
                p.role = PlayerRole::Player;
                player_count += 1;
            }
        }

        self.emit_public_event(
            state,
            "Returned to game selection.".to_owned(),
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
        let selected_id = state
            .selected_game_id
            .as_deref()
            .ok_or_else(|| "select a game before changing house rules".to_owned())?
            .to_owned();
        let game = self
            .inner
            .registry
            .get(&selected_id)
            .ok_or_else(|| "selected game not found".to_owned())?;
        game.validate_rules(&rules)?;

        let all_presets = self.combined_presets(state);
        state.active_preset_id = matching_preset_id(&selected_id, &rules, &all_presets);
        state.active_rules = rules;
        self.broadcast_room_updated(state);
        Ok(())
    }

    fn apply_preset(&self, state: &mut RoomState, preset_id: &str) -> Result<(), String> {
        if state.status != RoomStatus::Lobby {
            return Err("presets can only be applied in the lobby".to_owned());
        }
        let selected_id = state
            .selected_game_id
            .as_deref()
            .ok_or_else(|| "select a game before applying a preset".to_owned())?
            .to_owned();
        let preset = self
            .find_any_preset(state, preset_id)
            .ok_or_else(|| format!("preset '{preset_id}' not found"))?;
        if preset.game_id != selected_id {
            return Err(format!(
                "preset '{}' is for game '{}', not '{}'",
                preset.name, preset.game_id, selected_id
            ));
        }
        let game = self
            .inner
            .registry
            .get(&selected_id)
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
        let selected_id = state
            .selected_game_id
            .as_deref()
            .ok_or_else(|| "select a game before saving a preset".to_owned())?
            .to_owned();
        let game = self
            .inner
            .registry
            .get(&selected_id)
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
        let selected_id = state
            .selected_game_id
            .as_deref()
            .ok_or_else(|| "select a game before starting".to_owned())?
            .to_owned();
        let game = self
            .inner
            .registry
            .get(&selected_id)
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
        state.last_anim_hints.clear();
        state.last_move_summary = Some(format!("{} started!", descriptor.name));
        state.last_anim_seq += 1;

        self.broadcast_room_updated(state);
        self.broadcast_game_states(state);

        // Clear transient bot/turn presence once a move commits.
        if !state.presence.is_empty() {
            state.presence.clear();
            self.publish_presence(state);
        }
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
        state.last_anim_hints.clear();
        state.last_move_summary = None;
        if !state.presence.is_empty() {
            state.presence.clear();
            self.publish_presence(state);
        }

        let max_players = self.game_seat_cap(state.selected_game_id.as_deref());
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
        let mut hints = Vec::new();
        let mut last_summary = None;
        for event in &events {
            if !event.animation_hints.is_empty() {
                hints.extend(event.animation_hints.clone());
            }
            if !event.summary.trim().is_empty() {
                last_summary = Some(event.summary.clone());
            }
        }
        if !hints.is_empty() {
            state.last_anim_seq += 1;
            state.last_anim_hints = hints;
        }
        if let Some(summary) = last_summary {
            state.last_move_summary = Some(summary);
        }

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

        // Clear transient bot/turn presence once a move commits.
        if !state.presence.is_empty() {
            state.presence.clear();
            self.publish_presence(state);
        }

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
        let cids: Vec<u64> = state
            .connections
            .iter()
            .filter_map(|(&cid, c)| {
                matches!(&c.role, ConnRole::Player(pid) if pid == &recipient.id).then_some(cid)
            })
            .collect();
        if cids.is_empty() {
            return;
        }
        let msg = ServerMsg::PrivateReveal {
            title: reveal.title,
            subtitle: reveal.subtitle,
            cards: reveal.cards,
            reason: reveal.reason,
        };
        for conn_id in cids {
            send_to_conn(state, conn_id, msg.clone());
        }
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
        let stamped_scene = stamp_table_scene(state, game.project_table_scene());
        let spectator_view = game.project_for_player_json(None);

        for conn in state.connections.values() {
            match &conn.role {
                ConnRole::Unjoined => {}
                ConnRole::Tv => {
                    let _ = conn.tx.send(ServerMsg::GameState {
                        game_id: game_id.clone(),
                        view: tv_view.clone(),
                        table_scene: Some(Box::new(stamped_scene.clone())),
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
                        table_scene: None,
                    });
                }
            }
        }
    }

    fn publish_tv_snapshot(&self, state: &RoomState) {
        let visual_packs = self.inner.packs.list_summaries();
        let active_pack = state
            .selected_game_id
            .as_deref()
            .and_then(|gid| state.active_packs.get(gid))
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
            table_scene: state
                .active_game
                .as_ref()
                .map(|g| stamp_table_scene(state, g.project_table_scene())),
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

fn stamp_table_scene(state: &RoomState, mut scene: TableSceneSpec) -> TableSceneSpec {
    if scene.last_move_summary.is_none() {
        scene.last_move_summary = state.last_move_summary.clone();
    }
    scene.animation_seq = state.last_anim_seq;
    scene.animation_hints = state.last_anim_hints.clone();
    if scene.current_player_id.is_none() {
        scene.current_player_id = scene
            .seats
            .iter()
            .find(|s| s.is_active)
            .map(|s| s.player_id.clone());
    }
    if scene.next_player_id.is_none()
        && scene.seats.len() >= 2
        && let Some(curr) = scene.current_player_id.as_ref()
        && let Some(idx) = scene.seats.iter().position(|s| &s.player_id == curr)
    {
        let next_idx = match scene.turn_direction {
            platform_core::TurnDirection::Clockwise => (idx + 1) % scene.seats.len(),
            platform_core::TurnDirection::CounterClockwise => {
                (idx + scene.seats.len() - 1) % scene.seats.len()
            }
        };
        scene.next_player_id = Some(scene.seats[next_idx].player_id.clone());
    }
    scene
}

fn detect_avatar_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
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
    SysRng
        .try_next_u64()
        .expect("operating system random number generator failed")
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
        let idx = (next_seed() as usize) % ALPHABET.len();
        code.push(ALPHABET[idx] as char);
    }
    RoomCode(code)
}

fn remember_ip(known_ips: &mut Vec<IpAddr>, peer_ip: Option<IpAddr>) {
    if let Some(ip) = peer_ip.map(|ip| ip.to_canonical())
        && !ip.is_loopback()
        && !known_ips.contains(&ip)
    {
        known_ips.push(ip);
    }
}

fn find_participant_by_ip(participants: &[Participant], peer_ip: Option<IpAddr>) -> Option<usize> {
    let ip = peer_ip.map(|ip| ip.to_canonical())?;
    if ip.is_loopback() {
        return None;
    }
    participants
        .iter()
        .position(|p| !p.is_bot && !p.connected && p.known_ips.contains(&ip))
        .or_else(|| {
            participants
                .iter()
                .position(|p| !p.is_bot && p.known_ips.contains(&ip))
        })
}

fn ensure_unique_name(participants: &[Participant], base: &str) -> String {
    if !participants
        .iter()
        .any(|p| p.name.eq_ignore_ascii_case(base))
    {
        return base.to_owned();
    }
    for n in 2..1000 {
        let suffix = format!(" {n}");
        let max_base = MAX_NAME_CHARS.saturating_sub(suffix.chars().count());
        let trimmed_base: String = base.chars().take(max_base).collect();
        let candidate = format!("{}{}", trimmed_base.trim_end(), suffix);
        if !participants
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&candidate))
        {
            return candidate;
        }
    }
    base.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn test_room() -> RoomController {
        let registry = GameRegistry::default_catalog();
        let presets = PresetStore::load(None);
        let packs = PackStore::load(None, &registry.descriptors());
        let (room, _tv_rx, _sfx_rx) = RoomController::new(RoomInit {
            room_code: RoomCode("TEST".to_owned()),
            host_urls: vec!["http://192.168.1.10:8080".to_owned()],
            mdns_url: None,
            primary_join_url: "http://192.168.1.10:8080".to_owned(),
            qr_svg: "<svg></svg>".to_owned(),
            registry,
            presets,
            packs,
            bot_delay_ms: 10,
        });
        room
    }

    #[test]
    fn ip_remembered_reconnects_new_tab_without_token_and_prevents_duplicate_names() {
        let room = test_room();
        let ip_a = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 42));
        let ip_b = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 99));

        // First join from device A
        let (c1, mut rx1) = room.register_connection_with_ip(Some(ip_a));
        room.handle_client_msg(
            c1,
            ClientMsg::Join {
                name: "Patrick".to_owned(),
                avatar: AvatarId(0),
                avatar_profile: None,
                session_token: None,
                as_tv: false,
            },
        );
        let (pid1, tok1) = match rx1.try_recv().expect("welcome 1") {
            ServerMsg::Welcome {
                player_id: Some(pid),
                session_token: Some(tok),
                room,
                ..
            } => {
                assert_eq!(room.players.len(), 1);
                assert_eq!(room.players[0].name, "Patrick");
                (pid, tok)
            }
            other => panic!("unexpected msg: {other:?}"),
        };

        // Second tab from same IP resumes without session token
        let (c2, mut rx2) = room.register_connection_with_ip(Some(ip_a));
        room.handle_client_msg(
            c2,
            ClientMsg::Resume {
                session_token: None,
            },
        );
        match rx2.try_recv().expect("welcome 2") {
            ServerMsg::Welcome {
                player_id: Some(pid),
                session_token: Some(tok),
                room,
                ..
            } => {
                assert_eq!(pid, pid1);
                assert_eq!(tok, tok1);
                assert_eq!(room.players.len(), 1);
            }
            other => panic!("unexpected msg: {other:?}"),
        }

        // Fresh Join from same IP without token also rebinds existing seat
        let (c3, mut rx3) = room.register_connection_with_ip(Some(ip_a));
        room.handle_client_msg(
            c3,
            ClientMsg::Join {
                name: "Patrick".to_owned(),
                avatar: AvatarId(1),
                avatar_profile: None,
                session_token: None,
                as_tv: false,
            },
        );
        match rx3.try_recv().expect("welcome 3") {
            ServerMsg::Welcome {
                player_id: Some(pid),
                room,
                ..
            } => {
                assert_eq!(pid, pid1);
                assert_eq!(room.players.len(), 1);
            }
            other => panic!("unexpected msg: {other:?}"),
        }

        // Different LAN device joining with same name gets unique suffix
        let (c4, mut rx4) = room.register_connection_with_ip(Some(ip_b));
        room.handle_client_msg(
            c4,
            ClientMsg::Join {
                name: "Patrick".to_owned(),
                avatar: AvatarId(2),
                avatar_profile: None,
                session_token: None,
                as_tv: false,
            },
        );
        match rx4.try_recv().expect("welcome 4") {
            ServerMsg::Welcome {
                player_id: Some(pid),
                room,
                ..
            } => {
                assert_ne!(pid, pid1);
                assert_eq!(room.players.len(), 2);
                assert_eq!(room.players[1].name, "Patrick 2");
            }
            other => panic!("unexpected msg: {other:?}"),
        }

        // Closing c1 leaves Patrick connected via c2/c3
        room.unregister_connection(c1);
        let info = room.info_payload();
        let patrick = info.room.players.iter().find(|p| p.id == pid1).unwrap();
        assert!(patrick.connected);
    }

    #[test]
    fn loopback_ip_does_not_auto_rebind_on_resume_without_token() {
        let room = test_room();
        let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);

        let (c1, mut rx1) = room.register_connection_with_ip(Some(loopback));
        room.handle_client_msg(
            c1,
            ClientMsg::Join {
                name: "Alice".to_owned(),
                avatar: AvatarId(0),
                avatar_profile: None,
                session_token: None,
                as_tv: false,
            },
        );
        assert!(matches!(rx1.try_recv(), Ok(ServerMsg::Welcome { .. })));

        let (c2, mut rx2) = room.register_connection_with_ip(Some(loopback));
        room.handle_client_msg(
            c2,
            ClientMsg::Resume {
                session_token: None,
            },
        );
        assert!(matches!(rx2.try_recv(), Ok(ServerMsg::ResumeDenied)));
    }
}
