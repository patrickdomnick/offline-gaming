use crate::audio::play_sfx_with_volume;
use crate::packs::{find_active_pack, sfx_asset_url};
use game_cabo::{CaboAction, CaboPlayerView, CaboTvView};
use gloo_storage::{LocalStorage, Storage};
use gloo_timers::callback::Timeout;
use leptos::prelude::*;
use platform_core::{
    AvatarId, ClientMsg, EventEntry, GameDescriptor, PlayerAvatar, PlayerId, PlayerInfo,
    PlayerPresence, RevealReason, RevealedCard, RoomSnapshot, RoomStatus, RulePreset, ServerMsg,
    SessionToken, SfxCue, TableSceneSpec, TvSnapshot, VisualPackSummary,
};
use serde::Serialize;
use std::cell::RefCell;
use std::collections::BTreeMap;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};

pub const STORAGE_SESSION_TOKEN: &str = "offline_gaming_session_token";
pub const STORAGE_PLAYER_NAME: &str = "offline_gaming_player_name";
pub const STORAGE_PLAYER_AVATAR: &str = "offline_gaming_player_avatar";
pub const STORAGE_PLAYER_AVATAR_PROFILE: &str = "offline_gaming_player_avatar_profile";
pub const STORAGE_MUTED: &str = "offline_gaming_muted";
pub const STORAGE_SFX_VOLUME: &str = "offline_gaming_sfx_volume";
pub const STORAGE_AMBIENCE_VOLUME: &str = "offline_gaming_ambience_volume";
pub const STORAGE_NARRATOR_ENABLED: &str = "offline_gaming_narrator_enabled";
pub const STORAGE_REDUCED_MOTION: &str = "offline_gaming_reduced_motion";

const MAX_EVENT_LOG: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionStatus {
    Connecting,
    Connected,
    Reconnecting,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingReveal {
    pub title: String,
    pub subtitle: String,
    pub cards: Vec<RevealedCard>,
    pub reason: RevealReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinProfile {
    pub name: String,
    pub avatar: AvatarId,
    pub avatar_profile: PlayerAvatar,
    pub as_tv: bool,
}

type OutgoingSender = RefCell<Option<Box<dyn Fn(ClientMsg)>>>;

thread_local! {
    static WS_SENDER: OutgoingSender = RefCell::new(None);
    static ERROR_TIMER: RefCell<Option<Timeout>> = const { RefCell::new(None) };
}

pub fn set_ws_sender(sender: impl Fn(ClientMsg) + 'static) {
    WS_SENDER.with(|cell| {
        *cell.borrow_mut() = Some(Box::new(sender));
    });
}

pub fn clear_ws_sender() {
    WS_SENDER.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

pub fn send_client_msg(msg: ClientMsg) {
    WS_SENDER.with(|cell| {
        if let Some(sender) = cell.borrow().as_ref() {
            sender(msg);
        }
    });
}

pub fn load_stored_token() -> Option<SessionToken> {
    LocalStorage::get::<String>(STORAGE_SESSION_TOKEN)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(SessionToken)
}

pub fn store_token(token: &SessionToken) {
    let _ = LocalStorage::set(STORAGE_SESSION_TOKEN, token.as_str());
}

pub fn clear_stored_token() {
    LocalStorage::delete(STORAGE_SESSION_TOKEN);
}

pub fn load_stored_name() -> String {
    LocalStorage::get::<String>(STORAGE_PLAYER_NAME).unwrap_or_default()
}

pub fn store_name(name: &str) {
    let _ = LocalStorage::set(STORAGE_PLAYER_NAME, name);
}

pub fn load_stored_avatar() -> AvatarId {
    let raw = LocalStorage::get::<u8>(STORAGE_PLAYER_AVATAR).unwrap_or(0);
    AvatarId(raw % 8)
}

pub fn store_avatar(avatar: AvatarId) {
    let _ = LocalStorage::set(STORAGE_PLAYER_AVATAR, avatar.0 % 8);
}

pub fn load_stored_muted() -> bool {
    LocalStorage::get::<bool>(STORAGE_MUTED).unwrap_or(false)
}

pub fn store_muted(muted: bool) {
    let _ = LocalStorage::set(STORAGE_MUTED, muted);
}

pub fn load_stored_avatar_profile(fallback: AvatarId) -> PlayerAvatar {
    LocalStorage::get::<PlayerAvatar>(STORAGE_PLAYER_AVATAR_PROFILE)
        .map(|p| p.sanitized(fallback))
        .unwrap_or_else(|_| PlayerAvatar::from_avatar_id(fallback))
}

pub fn store_avatar_profile(profile: &PlayerAvatar) {
    let mut copy = profile.clone();
    copy.photo_url = None;
    let _ = LocalStorage::set(STORAGE_PLAYER_AVATAR_PROFILE, copy);
}

pub fn load_stored_sfx_volume() -> f32 {
    LocalStorage::get::<f32>(STORAGE_SFX_VOLUME)
        .unwrap_or(0.85)
        .clamp(0.0, 1.0)
}

pub fn store_sfx_volume(v: f32) {
    let _ = LocalStorage::set(STORAGE_SFX_VOLUME, v.clamp(0.0, 1.0));
}

pub fn load_stored_ambience_volume() -> f32 {
    LocalStorage::get::<f32>(STORAGE_AMBIENCE_VOLUME)
        .unwrap_or(0.35)
        .clamp(0.0, 1.0)
}

pub fn store_ambience_volume(v: f32) {
    let _ = LocalStorage::set(STORAGE_AMBIENCE_VOLUME, v.clamp(0.0, 1.0));
}

pub fn load_stored_narrator_enabled() -> bool {
    LocalStorage::get::<bool>(STORAGE_NARRATOR_ENABLED).unwrap_or(true)
}

pub fn store_narrator_enabled(enabled: bool) {
    let _ = LocalStorage::set(STORAGE_NARRATOR_ENABLED, enabled);
}

pub fn load_stored_reduced_motion() -> bool {
    LocalStorage::get::<bool>(STORAGE_REDUCED_MOTION).unwrap_or(false)
}

pub fn store_reduced_motion(enabled: bool) {
    let _ = LocalStorage::set(STORAGE_REDUCED_MOTION, enabled);
}

/// Uploads validated selfie image bytes (`PNG`/`JPEG`/`WebP`) to `/api/avatar-photo`.
pub fn upload_avatar_photo_async(session_token: String, bytes: Vec<u8>, state: AppState) {
    spawn_local(async move {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Ok(headers) = web_sys::Headers::new() else {
            return;
        };
        let _ = headers.set("X-Session-Token", &session_token);
        let array = js_sys::Uint8Array::from(bytes.as_slice());
        let init = web_sys::RequestInit::new();
        init.set_method("POST");
        init.set_headers(&headers);
        init.set_body(&array);
        let Ok(req) = web_sys::Request::new_with_str_and_init("/api/avatar-photo", &init) else {
            return;
        };
        match JsFuture::from(window.fetch_with_request(&req)).await {
            Ok(resp_val) => {
                if let Ok(resp) = resp_val.dyn_into::<web_sys::Response>()
                    && !resp.ok()
                {
                    state.flash_error(format!(
                        "Could not upload avatar photo (HTTP {}).",
                        resp.status()
                    ));
                }
            }
            Err(_) => {
                state.flash_error("Network error uploading avatar photo.".to_owned());
            }
        }
    });
}

/// Removes the current player's uploaded avatar selfie photo via `DELETE /api/avatar-photo`.
pub fn delete_avatar_photo_async(session_token: String, state: AppState) {
    spawn_local(async move {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Ok(headers) = web_sys::Headers::new() else {
            return;
        };
        let _ = headers.set("X-Session-Token", &session_token);
        let init = web_sys::RequestInit::new();
        init.set_method("DELETE");
        init.set_headers(&headers);
        let Ok(req) = web_sys::Request::new_with_str_and_init("/api/avatar-photo", &init) else {
            return;
        };
        let _ = JsFuture::from(window.fetch_with_request(&req)).await;
        state.pending_selfie_bytes.set(None);
    });
}

/// Shared reactive state store passed via Leptos context across phone and TV views.
#[derive(Clone, Copy)]
pub struct AppState {
    pub is_tv_route: bool,
    pub connection: RwSignal<ConnectionStatus>,
    pub joined: RwSignal<bool>,
    pub auto_resuming: RwSignal<bool>,
    pub pending_join: RwSignal<Option<JoinProfile>>,
    pub player_id: RwSignal<Option<PlayerId>>,
    pub session_token: RwSignal<Option<SessionToken>>,
    pub host_urls: RwSignal<Vec<String>>,
    pub mdns_url: RwSignal<Option<String>>,
    pub qr_svg: RwSignal<String>,
    pub room: RwSignal<Option<RoomSnapshot>>,
    pub game_catalog: RwSignal<Vec<GameDescriptor>>,
    pub presets: RwSignal<Vec<RulePreset>>,
    pub visual_packs: RwSignal<Vec<VisualPackSummary>>,
    pub active_packs: RwSignal<BTreeMap<String, String>>,
    pub tv_active_pack: RwSignal<Option<String>>,
    pub active_game_state: RwSignal<Option<(String, serde_json::Value)>>,
    pub tv_table_scene: RwSignal<Option<TableSceneSpec>>,
    pub presence_map: RwSignal<BTreeMap<PlayerId, PlayerPresence>>,
    pub cabo_player_view: RwSignal<Option<CaboPlayerView>>,
    pub cabo_tv_view: RwSignal<Option<CaboTvView>>,
    pub private_reveal: RwSignal<Option<PendingReveal>>,
    pub events: RwSignal<Vec<EventEntry>>,
    pub last_error: RwSignal<Option<String>>,
    pub pack_status: RwSignal<Option<(bool, String)>>,
    pub muted: RwSignal<bool>,
    pub sfx_volume: RwSignal<f32>,
    pub ambience_volume: RwSignal<f32>,
    pub narrator_enabled: RwSignal<bool>,
    pub reduced_motion: RwSignal<bool>,
    pub settings_open: RwSignal<bool>,
    pub draft_name: RwSignal<String>,
    pub draft_avatar: RwSignal<AvatarId>,
    pub draft_avatar_profile: RwSignal<PlayerAvatar>,
    pub pending_selfie_bytes: RwSignal<Option<Vec<u8>>>,
}

impl AppState {
    pub fn new(is_tv_route: bool) -> Self {
        let initial_token = if is_tv_route {
            None
        } else {
            load_stored_token()
        };
        let initial_name = load_stored_name();
        let initial_avatar = load_stored_avatar();
        let initial_profile = load_stored_avatar_profile(initial_avatar);
        let initial_muted = load_stored_muted();
        let initial_sfx_vol = load_stored_sfx_volume();
        let initial_amb_vol = load_stored_ambience_volume();
        let initial_narrator = load_stored_narrator_enabled();
        let initial_reduced = load_stored_reduced_motion();

        let pending_join = if is_tv_route {
            Some(JoinProfile {
                name: "TV Stage".to_owned(),
                avatar: AvatarId(0),
                avatar_profile: PlayerAvatar::default(),
                as_tv: true,
            })
        } else {
            None
        };
        let auto_resuming = !is_tv_route && initial_token.is_some();

        Self {
            is_tv_route,
            connection: RwSignal::new(ConnectionStatus::Connecting),
            joined: RwSignal::new(false),
            auto_resuming: RwSignal::new(auto_resuming),
            pending_join: RwSignal::new(pending_join),
            player_id: RwSignal::new(None),
            session_token: RwSignal::new(initial_token),
            host_urls: RwSignal::new(Vec::new()),
            mdns_url: RwSignal::new(None),
            qr_svg: RwSignal::new(String::new()),
            room: RwSignal::new(None),
            game_catalog: RwSignal::new(Vec::new()),
            presets: RwSignal::new(Vec::new()),
            visual_packs: RwSignal::new(Vec::new()),
            active_packs: RwSignal::new(BTreeMap::new()),
            tv_active_pack: RwSignal::new(None),
            active_game_state: RwSignal::new(None),
            tv_table_scene: RwSignal::new(None),
            presence_map: RwSignal::new(BTreeMap::new()),
            cabo_player_view: RwSignal::new(None),
            cabo_tv_view: RwSignal::new(None),
            private_reveal: RwSignal::new(None),
            events: RwSignal::new(Vec::new()),
            last_error: RwSignal::new(None),
            pack_status: RwSignal::new(None),
            muted: RwSignal::new(initial_muted),
            sfx_volume: RwSignal::new(initial_sfx_vol),
            ambience_volume: RwSignal::new(initial_amb_vol),
            narrator_enabled: RwSignal::new(initial_narrator),
            reduced_motion: RwSignal::new(initial_reduced),
            settings_open: RwSignal::new(false),
            draft_name: RwSignal::new(initial_name),
            draft_avatar: RwSignal::new(initial_avatar),
            draft_avatar_profile: RwSignal::new(initial_profile),
            pending_selfie_bytes: RwSignal::new(None),
        }
    }

    pub fn send(&self, msg: ClientMsg) {
        send_client_msg(msg);
    }

    pub fn send_game_action<T: Serialize>(&self, action: &T) {
        if let Ok(value) = serde_json::to_value(action) {
            self.send(ClientMsg::GameAction { action: value });
        }
    }

    pub fn send_cabo_action(&self, action: CaboAction) {
        self.send_game_action(&action);
    }

    pub fn send_select_visual_pack(&self, game_id: String, pack_id: Option<String>) {
        self.send(ClientMsg::SelectVisualPack { game_id, pack_id });
    }

    pub fn send_reload_visual_packs(&self) {
        self.send(ClientMsg::ReloadVisualPacks);
    }

    pub fn send_clear_selected_game(&self) {
        self.send(ClientMsg::ClearSelectedGame);
    }

    pub fn play_cue(&self, cue: SfxCue) {
        let muted = self.muted.get_untracked();
        if muted {
            return;
        }
        let vol = self.sfx_volume.get_untracked();
        let custom_url = self.active_pack_sfx_url_untracked(cue);
        play_sfx_with_volume(cue, false, vol, custom_url.as_deref());
    }

    pub fn active_pack(&self) -> Option<VisualPackSummary> {
        let game_id = self.room.get()?.selected_game_id?;
        let packs = self.visual_packs.get();
        if self.is_tv_route
            && let Some(pid) = self.tv_active_pack.get()
            && let Some(found) = packs.iter().find(|p| p.id == pid)
        {
            return Some(found.clone());
        }
        let map = self.active_packs.get();
        find_active_pack(&game_id, &map, &packs).cloned()
    }

    pub fn active_pack_untracked(&self) -> Option<VisualPackSummary> {
        let game_id = self.room.get_untracked()?.selected_game_id?;
        let packs = self.visual_packs.get_untracked();
        if self.is_tv_route
            && let Some(pid) = self.tv_active_pack.get_untracked()
            && let Some(found) = packs.iter().find(|p| p.id == pid)
        {
            return Some(found.clone());
        }
        let map = self.active_packs.get_untracked();
        find_active_pack(&game_id, &map, &packs).cloned()
    }

    pub fn active_pack_for(&self, game_id: &str) -> Option<VisualPackSummary> {
        let map = self.active_packs.get();
        let packs = self.visual_packs.get();
        find_active_pack(game_id, &map, &packs).cloned()
    }

    pub fn active_pack_sfx_url_untracked(&self, cue: SfxCue) -> Option<String> {
        let pack = self.active_pack_untracked();
        sfx_asset_url(pack.as_ref(), cue.as_key())
    }

    pub fn join_as_player(&self, name: String, avatar: AvatarId) {
        let trimmed = name.trim().to_owned();
        if trimmed.is_empty() {
            self.flash_error("Please enter a nickname to join.".to_owned());
            return;
        }
        let profile_data = self.draft_avatar_profile.get_untracked().sanitized(avatar);
        store_name(&trimmed);
        store_avatar(avatar);
        store_avatar_profile(&profile_data);
        self.draft_name.set(trimmed.clone());
        self.draft_avatar.set(avatar);
        let profile = JoinProfile {
            name: trimmed.clone(),
            avatar,
            avatar_profile: profile_data.clone(),
            as_tv: false,
        };
        self.pending_join.set(Some(profile));
        self.play_cue(SfxCue::ButtonTap);
        self.send(ClientMsg::Join {
            name: trimmed,
            avatar,
            avatar_profile: Some(profile_data),
            session_token: self.session_token.get_untracked(),
            as_tv: false,
        });
    }

    pub fn send_handshake_on_connect(&self) {
        if self.is_tv_route {
            self.send(ClientMsg::Join {
                name: "TV Stage".to_owned(),
                avatar: AvatarId(0),
                avatar_profile: Some(PlayerAvatar::default()),
                session_token: None,
                as_tv: true,
            });
        } else if self.joined.get_untracked() {
            self.send(ClientMsg::Resume {
                session_token: self.session_token.get_untracked(),
            });
        } else if let Some(profile) = self.pending_join.get_untracked() {
            self.send(ClientMsg::Join {
                name: profile.name,
                avatar: profile.avatar,
                avatar_profile: Some(profile.avatar_profile),
                session_token: self.session_token.get_untracked(),
                as_tv: false,
            });
        } else {
            self.send(ClientMsg::Resume {
                session_token: self.session_token.get_untracked(),
            });
        }
    }

    pub fn toggle_mute(&self) {
        let next = !self.muted.get_untracked();
        self.muted.set(next);
        store_muted(next);
        if !next {
            self.play_cue(SfxCue::ButtonTap);
        }
    }

    pub fn flash_error(&self, message: String) {
        self.last_error.set(Some(message));
        let signal = self.last_error;
        let timeout = Timeout::new(5000, move || {
            signal.set(None);
        });
        ERROR_TIMER.with(|cell| {
            *cell.borrow_mut() = Some(timeout);
        });
    }

    fn sync_room_packs(&self, room: &RoomSnapshot) {
        self.active_packs.set(room.active_packs.clone());
        self.tv_active_pack.set(
            room.selected_game_id
                .as_deref()
                .and_then(|gid| room.active_packs.get(gid).cloned()),
        );
    }

    fn clear_game_views(&self) {
        self.active_game_state.set(None);
        self.tv_table_scene.set(None);
        self.cabo_player_view.set(None);
        self.cabo_tv_view.set(None);
        self.private_reveal.set(None);
    }

    pub fn send_presence(&self, presence: PlayerPresence) {
        if self.is_tv_route || !self.joined.get_untracked() {
            return;
        }
        send_client_msg(ClientMsg::Presence { presence });
    }

    #[allow(dead_code)]
    pub fn send_presence_idle(&self) {
        self.send_presence(PlayerPresence::default());
    }

    pub fn apply_game_state(&self, game_id: String, view: serde_json::Value) {
        if game_id == game_cabo::GAME_ID {
            if self.is_tv_route {
                if let Ok(tv_view) = serde_json::from_value::<CaboTvView>(view.clone()) {
                    self.cabo_tv_view.set(Some(tv_view));
                }
            } else if let Ok(player_view) = serde_json::from_value::<CaboPlayerView>(view.clone()) {
                self.cabo_player_view.set(Some(player_view));
            }
        }
        self.active_game_state.set(Some((game_id, view)));
    }

    #[allow(dead_code)]
    pub fn handle_tv_snapshot(&self, snap: TvSnapshot) {
        let game_id = snap.room.selected_game_id.clone();
        self.host_urls.set(snap.host_urls);
        self.mdns_url.set(snap.mdns_url);
        self.qr_svg.set(snap.qr_svg);
        self.game_catalog.set(snap.game_catalog);
        self.presets.set(snap.presets);
        self.visual_packs.set(snap.visual_packs);
        self.active_packs.set(snap.room.active_packs.clone());
        self.tv_active_pack.set(snap.active_pack.map(|p| p.id));
        self.tv_table_scene.set(snap.table_scene);
        self.events.set(snap.recent_events);
        let status = snap.room.status;
        self.room.set(Some(snap.room));
        if status == RoomStatus::Lobby {
            self.clear_game_views();
        } else if let (Some(gid), Some(view)) = (game_id, snap.active_game_view) {
            self.apply_game_state(gid, view);
        }
    }

    pub fn handle_server_msg(&self, msg: ServerMsg) {
        match msg {
            ServerMsg::Welcome {
                player_id,
                session_token,
                is_tv,
                host_urls,
                mdns_url,
                qr_svg,
                room,
                game_catalog,
                presets,
                visual_packs,
            } => {
                if let Some(tok) = session_token.clone() {
                    if !is_tv {
                        store_token(&tok);
                    }
                    self.session_token.set(Some(tok));
                }
                if let Some(pid) = player_id.clone()
                    && let Some(me) = room
                        .players
                        .iter()
                        .chain(room.spectators.iter())
                        .find(|p| p.id == pid)
                {
                    self.draft_name.set(me.name.clone());
                    self.draft_avatar.set(me.avatar);
                    self.draft_avatar_profile.set(me.avatar_profile.clone());
                    store_name(&me.name);
                    store_avatar(me.avatar);
                    store_avatar_profile(&me.avatar_profile);
                }
                if !is_tv
                    && let Some(tok) = session_token.clone()
                    && let Some(bytes) = self.pending_selfie_bytes.get_untracked()
                {
                    self.pending_selfie_bytes.set(None);
                    upload_avatar_photo_async(tok.as_str().to_owned(), bytes, *self);
                }
                self.player_id.set(player_id);
                self.host_urls.set(host_urls);
                self.mdns_url.set(mdns_url);
                self.qr_svg.set(qr_svg);
                self.game_catalog.set(game_catalog);
                self.presets.set(presets);
                self.visual_packs.set(visual_packs);
                self.sync_room_packs(&room);
                self.room.set(Some(room));
                self.joined.set(true);
                self.pending_join.set(None);
                self.auto_resuming.set(false);
                self.last_error.set(None);
            }
            ServerMsg::RoomUpdated {
                room,
                presets,
                visual_packs,
            } => {
                let status = room.status;
                self.visual_packs.set(visual_packs);
                self.sync_room_packs(&room);
                self.room.set(Some(room));
                self.presets.set(presets);
                if status == RoomStatus::Lobby {
                    self.clear_game_views();
                }
            }
            ServerMsg::GameState {
                game_id,
                view,
                table_scene,
            } => {
                if let Some(scene) = table_scene {
                    self.tv_table_scene.set(Some(*scene));
                }
                self.apply_game_state(game_id, view);
            }
            ServerMsg::PrivateReveal {
                title,
                subtitle,
                cards,
                reason,
            } => {
                self.private_reveal.set(Some(PendingReveal {
                    title,
                    subtitle,
                    cards,
                    reason,
                }));
                self.play_cue(SfxCue::CardFlip);
            }
            ServerMsg::EventFeed {
                event_id,
                summary,
                sfx,
            } => {
                self.play_cue(sfx);
                self.events.update(|list| {
                    list.insert(
                        0,
                        EventEntry {
                            event_id,
                            summary,
                            sfx,
                        },
                    );
                    if list.len() > MAX_EVENT_LOG {
                        list.truncate(MAX_EVENT_LOG);
                    }
                });
            }
            ServerMsg::PresenceUpdate { states } => {
                self.presence_map.set(states);
            }
            ServerMsg::ResumeDenied => {
                clear_stored_token();
                self.session_token.set(None);
                self.auto_resuming.set(false);
                self.pending_join.set(None);
                if self.joined.get_untracked() && !self.is_tv_route {
                    self.joined.set(false);
                    self.player_id.set(None);
                    self.room.set(None);
                    self.clear_game_views();
                    self.flash_error(
                        "Your previous session ended — please join the room again.".to_owned(),
                    );
                }
            }
            ServerMsg::Error { message } => {
                let lower = message.to_ascii_lowercase();
                if !self.is_tv_route
                    && (lower.contains("removed")
                        || lower.contains("kicked")
                        || lower.contains("took over"))
                {
                    clear_stored_token();
                    self.session_token.set(None);
                    self.joined.set(false);
                    self.player_id.set(None);
                    self.pending_join.set(None);
                    self.auto_resuming.set(false);
                    self.clear_game_views();
                } else if !self.joined.get_untracked() && !self.is_tv_route {
                    self.pending_join.set(None);
                    self.auto_resuming.set(false);
                    if lower.contains("session") || lower.contains("token") {
                        clear_stored_token();
                        self.session_token.set(None);
                    }
                }
                self.play_cue(SfxCue::Penalty);
                self.flash_error(message);
            }
            ServerMsg::Pong => {}
        }
    }

    pub fn me(&self) -> Option<PlayerInfo> {
        let pid = self.player_id.get()?;
        let room = self.room.get()?;
        room.players
            .iter()
            .chain(room.spectators.iter())
            .find(|p| p.id == pid)
            .cloned()
    }

    pub fn is_host(&self) -> bool {
        self.me().is_some_and(|p| p.is_host)
    }

    pub fn is_spectator(&self) -> bool {
        let Some(pid) = self.player_id.get() else {
            return false;
        };
        let Some(room) = self.room.get() else {
            return false;
        };
        room.spectators.iter().any(|p| p.id == pid)
    }

    pub fn active_game_descriptor(&self) -> Option<GameDescriptor> {
        let room = self.room.get()?;
        let gid = room.selected_game_id.as_deref()?;
        self.game_catalog.get().into_iter().find(|g| g.id == gid)
    }
}
