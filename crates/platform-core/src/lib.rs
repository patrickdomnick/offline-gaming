//! Shared platform types, wire protocol, schema-driven rule definitions, and
//! pluggable [`GameModule`] contracts used by the server, Bevy 3D TV host, and
//! Leptos WASM mobile client.

pub mod game;
pub mod ids;
pub mod protocol;
pub mod rules;

pub use game::{GameActionError, GameEvent, GameModule, PrivateRevealEvent};
pub use ids::{AVATAR_CATALOG, AvatarId, AvatarSpec, PlayerId, PlayerRole, RoomCode, SessionToken};
pub use protocol::{
    ClientMsg, EventEntry, HostCommand, PlayerInfo, RevealReason, RoomSnapshot, RoomStatus,
    ServerMsg, SfxCue, TvSnapshot,
};
pub use rules::{
    GameDescriptor, RuleFieldKind, RuleFieldSchema, RulePreset, RuleValue,
    validate_rules_against_schema,
};
