use serde::{Deserialize, Serialize};
use std::fmt;

/// Unique identifier for a player or bot seat within a room.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlayerId(pub String);

impl PlayerId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PlayerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for PlayerId {
    fn from(s: &str) -> Self {
        Self(s.to_owned())
    }
}

/// Opaque session token persisted in browser `localStorage` for seamless reconnection.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionToken(pub String);

impl SessionToken {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Short human-friendly identifier for a local party room.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RoomCode(pub String);

impl RoomCode {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RoomCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Index into [`AVATAR_CATALOG`] representing a PlayLink game-show studio avatar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct AvatarId(pub u8);

impl AvatarId {
    pub fn clamped(self) -> AvatarSpec {
        let idx = (self.0 as usize) % AVATAR_CATALOG.len();
        AVATAR_CATALOG[idx]
    }
}

/// Visual definition for one of the 8 PlayLink studio avatars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvatarSpec {
    pub id: u8,
    pub label: &'static str,
    pub glyph: &'static str,
    pub color_hex: &'static str,
    pub rgb: [u8; 3],
}

/// Shared studio avatar catalog used consistently on TV (3D totems) and phones (badges).
pub const AVATAR_CATALOG: [AvatarSpec; 8] = [
    AvatarSpec {
        id: 0,
        label: "Nova",
        glyph: "★",
        color_hex: "#00D4FF",
        rgb: [0, 212, 255],
    },
    AvatarSpec {
        id: 1,
        label: "Blaze",
        glyph: "▲",
        color_hex: "#FF4D8D",
        rgb: [255, 77, 141],
    },
    AvatarSpec {
        id: 2,
        label: "Volt",
        glyph: "◆",
        color_hex: "#FFD166",
        rgb: [255, 209, 102],
    },
    AvatarSpec {
        id: 3,
        label: "Mint",
        glyph: "●",
        color_hex: "#2EE59D",
        rgb: [46, 229, 157],
    },
    AvatarSpec {
        id: 4,
        label: "Orbit",
        glyph: "⬟",
        color_hex: "#9B72FF",
        rgb: [155, 114, 255],
    },
    AvatarSpec {
        id: 5,
        label: "Coral",
        glyph: "♥",
        color_hex: "#FF7B54",
        rgb: [255, 123, 84],
    },
    AvatarSpec {
        id: 6,
        label: "Frost",
        glyph: "❄",
        color_hex: "#72EFDD",
        rgb: [114, 239, 221],
    },
    AvatarSpec {
        id: 7,
        label: "Spark",
        glyph: "✦",
        color_hex: "#F15BB5",
        rgb: [241, 91, 181],
    },
];

/// Participation role of a connected participant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlayerRole {
    #[default]
    Player,
    Spectator,
}
