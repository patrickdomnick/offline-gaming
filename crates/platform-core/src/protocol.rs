use crate::{
    AvatarId, GameDescriptor, PlayerAvatar, PlayerId, PlayerRole, RevealedCard, RoomCode,
    RulePreset, RuleValue, SessionToken, TableSceneSpec, VisualPackSummary,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Hard maximum number of seated players supported across the platform and 3D TV ring.
pub const MAX_ROOM_SEATS: usize = 8;

/// Public player metadata visible to the lobby, all phones, and the TV host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerInfo {
    pub id: PlayerId,
    pub name: String,
    pub avatar: AvatarId,
    #[serde(default)]
    pub avatar_profile: PlayerAvatar,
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
    #[serde(default)]
    pub selected_game_id: Option<String>,
    pub active_rules: BTreeMap<String, RuleValue>,
    pub active_preset_id: Option<String>,
    /// Map of `game_id` -> active Visual Pack ID selected by the Host.
    #[serde(default)]
    pub active_packs: BTreeMap<String, String>,
    #[serde(default = "default_max_seats")]
    pub max_seats: usize,
    pub players: Vec<PlayerInfo>,
    pub spectators: Vec<PlayerInfo>,
}

fn default_max_seats() -> usize {
    MAX_ROOM_SEATS
}

/// Why one or more cards were momentarily revealed privately to a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevealReason {
    InitialPeek,
    PeekOwn,
    SpyOther,
    SeeFuture,
    SecretInspect,
}

/// Synthesized audio cue identifiers shared by browser Web Audio, Visual Pack overrides,
/// and desktop Bevy audio.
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
    UnoCalled,
    SkipReverse,
    DrawPenalty,
    Bust,
    FlipSeven,
    NopeInterrupt,
    Explosion,
    Defuse,
    TrickWon,
    ColumnClear,
    BidLocked,
}

impl SfxCue {
    /// Returns the canonical snake_case filename key used by Visual Pack `sfx/<key>.{wav,ogg,mp3}`.
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Join => "join",
            Self::ButtonTap => "button_tap",
            Self::CardDeal => "card_deal",
            Self::CardFlip => "card_flip",
            Self::CardSwap => "card_swap",
            Self::AbilityTrigger => "ability_trigger",
            Self::CaboCalled => "cabo_called",
            Self::Penalty => "penalty",
            Self::RoundEnd => "round_end",
            Self::Victory => "victory",
            Self::Kamikaze => "kamikaze",
            Self::UnoCalled => "uno_called",
            Self::SkipReverse => "skip_reverse",
            Self::DrawPenalty => "draw_penalty",
            Self::Bust => "bust",
            Self::FlipSeven => "flip_seven",
            Self::NopeInterrupt => "nope_interrupt",
            Self::Explosion => "explosion",
            Self::Defuse => "defuse",
            Self::TrickWon => "trick_won",
            Self::ColumnClear => "column_clear",
            Self::BidLocked => "bid_locked",
        }
    }
}

/// A recent event entry displayed in the TV stage banner and phone ticker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventEntry {
    pub event_id: u64,
    pub summary: String,
    pub sfx: SfxCue,
}

/// Ephemeral diegetic player interaction state streamed live from smartphones (or AI bots) to TV.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PresenceActivity {
    #[default]
    Idle,
    BrowsingHand,
    HoldingCard,
    PeekingCard,
    AimingTarget,
    DecidingAction,
    CustomizingAvatar,
}

/// Real-time physical posture/focus cues for one player (strictly non-emote, strictly non-secret).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PlayerPresence {
    #[serde(default)]
    pub activity: PresenceActivity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused_card_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peeking_slot: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aiming_player_id: Option<PlayerId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aiming_slot: Option<usize>,
    #[serde(default)]
    pub updated_ms: u64,
}

/// WebSocket messages sent from a phone browser or `/tv` browser mirror to the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    Join {
        name: String,
        avatar: AvatarId,
        #[serde(default)]
        avatar_profile: Option<PlayerAvatar>,
        #[serde(default)]
        session_token: Option<SessionToken>,
        #[serde(default)]
        as_tv: bool,
    },
    /// Attempts to silently resume an existing seat by session token or remembered device IP.
    /// Never creates a new player seat; replies with `Welcome` (+ `GameState`) or `ResumeDenied`.
    Resume {
        #[serde(default)]
        session_token: Option<SessionToken>,
    },
    UpdateProfile {
        name: String,
        avatar: AvatarId,
        #[serde(default)]
        avatar_profile: Option<PlayerAvatar>,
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
    CombinePlayers {
        primary_player_id: PlayerId,
        secondary_player_id: PlayerId,
    },
    SelectGame {
        game_id: String,
    },
    ClearSelectedGame,
    SelectVisualPack {
        game_id: String,
        #[serde(default)]
        pack_id: Option<String>,
    },
    ReloadVisualPacks,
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
    /// Ephemeral real-time diegetic presence update from phone UI (no emotes, no secrets).
    Presence {
        presence: PlayerPresence,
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
        #[serde(default)]
        visual_packs: Vec<VisualPackSummary>,
    },
    RoomUpdated {
        room: RoomSnapshot,
        presets: Vec<RulePreset>,
        #[serde(default)]
        visual_packs: Vec<VisualPackSummary>,
    },
    GameState {
        game_id: String,
        view: serde_json::Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        table_scene: Option<Box<TableSceneSpec>>,
    },
    /// One-shot strictly private card reveal. Never persisted inside re-sent `GameState` views.
    PrivateReveal {
        title: String,
        subtitle: String,
        cards: Vec<RevealedCard>,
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
    /// Ephemeral presence map broadcast to TV viewers for live card-browse, peek, and aim posture.
    PresenceUpdate {
        states: BTreeMap<PlayerId, PlayerPresence>,
    },
    /// Sent in response to `ClientMsg::Resume` when neither the session token nor the device IP
    /// matches an existing seat in the room.
    ResumeDenied,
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
    #[serde(default)]
    pub visual_packs: Vec<VisualPackSummary>,
    #[serde(default)]
    pub active_pack: Option<VisualPackSummary>,
    pub active_game_view: Option<serde_json::Value>,
    #[serde(default)]
    pub table_scene: Option<TableSceneSpec>,
    pub recent_events: Vec<EventEntry>,
}

/// Host commands issued directly from the desktop TV host UI (mouse/keyboard/gamepad).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostCommand {
    StartGame,
    NextRound,
    ReturnToLobby,
    AddBot {
        name: Option<String>,
    },
    RemoveBot {
        bot_id: PlayerId,
    },
    SelectGame {
        game_id: String,
    },
    ClearSelectedGame,
    SelectVisualPack {
        game_id: String,
        pack_id: Option<String>,
    },
    ReloadVisualPacks,
    UpdateRules {
        rules: BTreeMap<String, RuleValue>,
    },
    ApplyPreset {
        preset_id: String,
    },
    SavePreset {
        name: String,
        description: String,
    },
    DeletePreset {
        preset_id: String,
    },
    KickPlayer {
        target_player_id: PlayerId,
    },
    ReplaceWithBot {
        target_player_id: PlayerId,
    },
    CombinePlayers {
        primary_player_id: PlayerId,
        secondary_player_id: PlayerId,
    },
    TransferHost {
        target_player_id: PlayerId,
    },
}
