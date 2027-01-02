//! Shared platform types, wire protocol, schema-driven rule definitions,
//! Visual Pack metadata, universal 3D table scene contracts, and pluggable
//! [`GameModule`] traits used by the server, Bevy 3D TV host, and Leptos WASM client.

pub mod game;
pub mod ids;
pub mod packs;
pub mod protocol;
pub mod rules;
pub mod table_scene;

pub use game::{GameActionError, GameEvent, GameModule, PrivateRevealEvent, RevealedCard};
pub use ids::{
    AVATAR_CATALOG, AvatarId, AvatarSpec, PlayerAvatar, PlayerId, PlayerRole, RoomCode,
    SessionToken,
};
pub use packs::{CardKeySpec, VisualPackStrings, VisualPackSummary, VisualPackTheme};
pub use protocol::{
    ClientMsg, EventEntry, HostCommand, MAX_ROOM_SEATS, PlayerInfo, PlayerPresence,
    PresenceActivity, RevealReason, RoomSnapshot, RoomStatus, ServerMsg, SfxCue, TvSnapshot,
};
pub use rules::{
    GameDescriptor, RuleFieldKind, RuleFieldSchema, RulePreset, RuleValue,
    validate_rules_against_schema,
};
pub use table_scene::{
    SceneAnimationHint, SceneCard, SceneSeat, SceneStanding, SceneZone, SeatCardLayout, StageMode,
    TableSceneSpec, TurnDirection,
};
