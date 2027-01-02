use crate::audio::play_sfx_with_pack;
use crate::packs::{find_active_pack, sfx_asset_url};
use game_cabo::{CaboAction, CaboPlayerView, CaboTvView};
use gloo_storage::{LocalStorage, Storage};
use gloo_timers::callback::Timeout;
use leptos::prelude::*;
use platform_core::{
    AvatarId, ClientMsg, EventEntry, GameDescriptor, PlayerId, PlayerInfo, RevealReason,
    RevealedCard, RoomSnapshot, RoomStatus, RulePreset, ServerMsg, SessionToken, SfxCue,
    TvSnapshot, VisualPackSummary,
};
use serde::Serialize;
use std::cell::RefCell;
use std::collections::BTreeMap;

pub const STORAGE_SESSION_TOKEN: &str = "offline_gaming_session_token";
pub const STORAGE_PLAYER_NAME: &str = "offline_gaming_player_name";
pub const STORAGE_PLAYER_AVATAR: &str = "offline_gaming_player_avatar";
pub const STORAGE_MUTED: &str = "offline_gaming_muted";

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

/// Shared reactive state store passed via Leptos context across phone and TV views.
#[derive(Clone, Copy)]
pub struct AppState {
    pub is_tv_route: bool,
    pub connection: RwSignal<ConnectionStatus>,
    pub joined: RwSignal<bool>,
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
    pub cabo_player_view: RwSignal<Option<CaboPlayerView>>,
    pub cabo_tv_view: RwSignal<Option<CaboTvView>>,
    pub private_reveal: RwSignal<Option<PendingReveal>>,
    pub events: RwSignal<Vec<EventEntry>>,
    pub last_error: RwSignal<Option<String>>,
    pub pack_status: RwSignal<Option<(bool, String)>>,
    pub muted: RwSignal<bool>,
    pub draft_name: RwSignal<String>,
    pub draft_avatar: RwSignal<AvatarId>,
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
        let initial_muted = load_stored_muted();

        let pending_join = if is_tv_route {
            Some(JoinProfile {
                name: "TV Stage".to_owned(),
                avatar: AvatarId(0),
                as_tv: true,
            })
        } else if initial_token.is_some() {
            let name = if initial_name.trim().is_empty() {
                "Player".to_owned()
            } else {
                initial_name.clone()
            };
            Some(JoinProfile {
                name,
                avatar: initial_avatar,
                as_tv: false,
            })
        } else {
            None
        };

        Self {
            is_tv_route,
            connection: RwSignal::new(ConnectionStatus::Connecting),
            joined: RwSignal::new(false),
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
            cabo_player_view: RwSignal::new(None),
            cabo_tv_view: RwSignal::new(None),
            private_reveal: RwSignal::new(None),
            events: RwSignal::new(Vec::new()),
            last_error: RwSignal::new(None),
            pack_status: RwSignal::new(None),
            muted: RwSignal::new(initial_muted),
            draft_name: RwSignal::new(initial_name),
            draft_avatar: RwSignal::new(initial_avatar),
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

    pub fn play_cue(&self, cue: SfxCue) {
        let muted = self.muted.get_untracked();
        if muted {
            return;
        }
        let custom_url = self.active_pack_sfx_url_untracked(cue);
        play_sfx_with_pack(cue, false, custom_url.as_deref());
    }

    pub fn active_pack(&self) -> Option<VisualPackSummary> {
        let game_id = self.room.get()?.selected_game_id;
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
        let game_id = self.room.get_untracked()?.selected_game_id;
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
        store_name(&trimmed);
        store_avatar(avatar);
        self.draft_name.set(trimmed.clone());
        self.draft_avatar.set(avatar);
        let profile = JoinProfile {
            name: trimmed.clone(),
            avatar,
            as_tv: false,
        };
        self.pending_join.set(Some(profile));
        self.play_cue(SfxCue::ButtonTap);
        self.send(ClientMsg::Join {
            name: trimmed,
            avatar,
            session_token: self.session_token.get_untracked(),
            as_tv: false,
        });
    }

    pub fn send_pending_join_if_any(&self) {
        if let Some(profile) = self.pending_join.get_untracked() {
            let token = if profile.as_tv {
                None
            } else {
                self.session_token.get_untracked()
            };
            self.send(ClientMsg::Join {
                name: profile.name,
                avatar: profile.avatar,
                session_token: token,
                as_tv: profile.as_tv,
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
        self.tv_active_pack
            .set(room.active_packs.get(&room.selected_game_id).cloned());
    }

    fn clear_game_views(&self) {
        self.active_game_state.set(None);
        self.cabo_player_view.set(None);
        self.cabo_tv_view.set(None);
        self.private_reveal.set(None);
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
        self.events.set(snap.recent_events);
        let status = snap.room.status;
        self.room.set(Some(snap.room));
        if status == RoomStatus::Lobby {
            self.clear_game_views();
        } else if let Some(view) = snap.active_game_view {
            self.apply_game_state(game_id, view);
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
                    store_name(&me.name);
                    store_avatar(me.avatar);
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
            ServerMsg::GameState { game_id, view } => {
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
            ServerMsg::Error { message } => {
                if !self.joined.get_untracked()
                    && !self.is_tv_route
                    && (message.to_lowercase().contains("session")
                        || message.to_lowercase().contains("token")
                        || message.to_lowercase().contains("kicked"))
                {
                    clear_stored_token();
                    self.session_token.set(None);
                    self.pending_join.set(None);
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
        self.game_catalog
            .get()
            .into_iter()
            .find(|g| g.id == room.selected_game_id)
    }
}
