use crate::{
    AvatarId, GameDescriptor, PlayerId, PlayerRole, RoomCode, RulePreset, RuleValue, SessionToken,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Public player metadata visible to the lobby, all phones, and the TV host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerInfo {
    pub id: PlayerId,
    pub name: String,
    pub avatar: AvatarId,
    pub is_host: bool,
    pub is_bot: bool,
    pub connected: bool,
    pub role: PlayerRole,
}

/// High-level lifecycle state of the room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RoomStatus {
    #[default]
    Lobby,
    Playing,
    GameOver,
}

/// Shared room state broadcast to phones and the TV stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomSnapshot {
    pub room_code: RoomCode,
    pub status: RoomStatus,
    pub selected_game_id: String,
    pub active_rules: BTreeMap<String, RuleValue>,
    pub active_preset_id: Option<String>,
    pub players: Vec<PlayerInfo>,
    pub spectators: Vec<PlayerInfo>,
}

/// Why a card value was momentarily revealed privately to a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevealReason {
    InitialPeek,
    PeekOwn,
    SpyOther,
}

/// Synthesized audio cue identifiers shared by browser Web Audio and desktop Bevy audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SfxCue {
    Join,
    ButtonTap,
    CardDeal,
    CardFlip,
    CardSwap,
    AbilityTrigger,
    CaboCalled,
    Penalty,
    RoundEnd,
    Victory,
    Kamikaze,
}

/// A recent event entry displayed in the TV stage banner and phone ticker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventEntry {
    pub event_id: u64,
    pub summary: String,
    pub sfx: SfxCue,
}

/// WebSocket messages sent from a phone browser or `/tv` browser mirror to the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    Join {
        name: String,
        avatar: AvatarId,
        #[serde(default)]
        session_token: Option<SessionToken>,
        #[serde(default)]
        as_tv: bool,
    },
    UpdateProfile {
        name: String,
        avatar: AvatarId,
    },
    TransferHost {
        target_player_id: PlayerId,
    },
    KickPlayer {
        target_player_id: PlayerId,
    },
    AddBot {
        #[serde(default)]
        name: Option<String>,
    },
    RemoveBot {
        bot_id: PlayerId,
    },
    ReplaceWithBot {
        target_player_id: PlayerId,
    },
    SelectGame {
        game_id: String,
    },
    UpdateRules {
        rules: BTreeMap<String, RuleValue>,
    },
    ApplyPreset {
        preset_id: String,
    },
    SavePreset {
        name: String,
        #[serde(default)]
        description: String,
    },
    DeletePreset {
        preset_id: String,
    },
    StartGame,
    NextRound,
    ReturnToLobby,
    GameAction {
        action: serde_json::Value,
    },
    Ping,
}

/// WebSocket messages sent from the server to connected clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg {
    Welcome {
        #[serde(default)]
        player_id: Option<PlayerId>,
        #[serde(default)]
        session_token: Option<SessionToken>,
        is_tv: bool,
        host_urls: Vec<String>,
        mdns_url: Option<String>,
        qr_svg: String,
        room: RoomSnapshot,
        game_catalog: Vec<GameDescriptor>,
        presets: Vec<RulePreset>,
    },
    RoomUpdated {
        room: RoomSnapshot,
        presets: Vec<RulePreset>,
    },
    GameState {
        game_id: String,
        view: serde_json::Value,
    },
    /// One-shot strictly private card reveal. Never persisted inside re-sent `GameState` views.
    PrivateReveal {
        card_value: u8,
        owner_id: PlayerId,
        slot_index: usize,
        reason: RevealReason,
    },
    EventFeed {
        event_id: u64,
        summary: String,
        sfx: SfxCue,
    },
    Error {
        message: String,
    },
    Pong,
}

/// Full TV stage snapshot delivered in-process from `crates/server` to Bevy `host-tv`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TvSnapshot {
    pub host_urls: Vec<String>,
    pub mdns_url: Option<String>,
    pub primary_join_url: String,
    pub qr_svg: String,
    pub room: RoomSnapshot,
    pub game_catalog: Vec<GameDescriptor>,
    pub presets: Vec<RulePreset>,
    pub active_game_view: Option<serde_json::Value>,
    pub recent_events: Vec<EventEntry>,
}

/// Host commands issued directly from the desktop TV host UI (mouse/keyboard/gamepad).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostCommand {
    StartGame,
    NextRound,
    ReturnToLobby,
    AddBot { name: Option<String> },
    RemoveBot { bot_id: PlayerId },
    SelectGame { game_id: String },
    UpdateRules { rules: BTreeMap<String, RuleValue> },
    ApplyPreset { preset_id: String },
    SavePreset { name: String, description: String },
    DeletePreset { preset_id: String },
    KickPlayer { target_player_id: PlayerId },
    TransferHost { target_player_id: PlayerId },
}
