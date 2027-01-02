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

/// Customizable PlayLink-style 3D/SVG player avatar profile.
///
/// Clients may customize colors, head shape, eyes, hair, hat, and glasses.
/// `photo_url` is strictly server-owned and always stripped from client-supplied payloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerAvatar {
    /// 0=round, 1=oval, 2=square, 3=hex, 4=cat, 5=bean.
    #[serde(default)]
    pub head_shape: u8,
    #[serde(default = "default_base_color")]
    pub base_color: String,
    #[serde(default = "default_body_color")]
    pub body_color: String,
    #[serde(default = "default_head_color")]
    pub head_color: String,
    /// 0=none, 1=cap, 2=beanie, 3=crown, 4=top_hat, 5=wizard, 6=halo.
    #[serde(default)]
    pub hat: u8,
    /// 0=classic, 1=happy, 2=wink, 3=fierce, 4=wide, 5=sleepy.
    #[serde(default)]
    pub eyes: u8,
    /// 0=none, 1=round, 2=shades, 3=visor, 4=monocle.
    #[serde(default)]
    pub glasses: u8,
    /// 0=none, 1=short, 2=spiky, 3=bob, 4=curly, 5=ponytail.
    #[serde(default)]
    pub hair: u8,
    /// Server-assigned relative URL (e.g. `/api/avatars/<player_id>?v=<seq>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo_url: Option<String>,
}

fn default_base_color() -> String {
    "#00D4FF".to_owned()
}

fn default_body_color() -> String {
    "#1E2942".to_owned()
}

fn default_head_color() -> String {
    "#FFD6B0".to_owned()
}

impl Default for PlayerAvatar {
    fn default() -> Self {
        Self::from_avatar_id(AvatarId(0))
    }
}

impl PlayerAvatar {
    pub const HEAD_SHAPE_COUNT: u8 = 6;
    pub const HAT_COUNT: u8 = 7;
    pub const EYES_COUNT: u8 = 6;
    pub const GLASSES_COUNT: u8 = 5;
    pub const HAIR_COUNT: u8 = 6;

    /// Builds a vibrant default avatar derived from a preset [`AvatarId`].
    pub fn from_avatar_id(id: AvatarId) -> Self {
        let spec = id.clamped();
        let body_palette = [
            "#1E3A5F", "#5F1E3F", "#5A4414", "#174E3E", "#3B2866", "#5E2A1E", "#184C54", "#551E4A",
        ];
        let head_palette = [
            "#FFE0BD", "#F1C27D", "#C68642", "#8D5524", "#FFDFC4", "#E0AC69", "#F5CBA7", "#B97A56",
        ];
        let idx = (spec.id as usize) % body_palette.len();
        Self {
            head_shape: spec.id % Self::HEAD_SHAPE_COUNT,
            base_color: spec.color_hex.to_owned(),
            body_color: body_palette[idx].to_owned(),
            head_color: head_palette[idx].to_owned(),
            hat: match spec.id {
                0 => 1,
                2 => 3,
                4 => 5,
                6 => 2,
                _ => 0,
            },
            eyes: spec.id % Self::EYES_COUNT,
            glasses: match spec.id {
                1 => 2,
                5 => 1,
                _ => 0,
            },
            hair: (spec.id + 1) % Self::HAIR_COUNT,
            photo_url: None,
        }
    }

    /// Returns a validated copy safe to accept from untrusted client payloads.
    ///
    /// Always clears `photo_url` so clients can never spoof arbitrary URLs.
    pub fn sanitized(&self, fallback: AvatarId) -> Self {
        let base = Self::from_avatar_id(fallback);
        Self {
            head_shape: self.head_shape % Self::HEAD_SHAPE_COUNT,
            base_color: sanitize_hex_color(&self.base_color, &base.base_color),
            body_color: sanitize_hex_color(&self.body_color, &base.body_color),
            head_color: sanitize_hex_color(&self.head_color, &base.head_color),
            hat: self.hat % Self::HAT_COUNT,
            eyes: self.eyes % Self::EYES_COUNT,
            glasses: self.glasses % Self::GLASSES_COUNT,
            hair: self.hair % Self::HAIR_COUNT,
            photo_url: None,
        }
    }
}

fn sanitize_hex_color(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() == 7
        && trimmed.starts_with('#')
        && trimmed.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
    {
        trimmed.to_ascii_uppercase()
    } else {
        fallback.to_owned()
    }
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
