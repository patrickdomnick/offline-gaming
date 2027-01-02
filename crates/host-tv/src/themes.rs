//! Per-game visual design language palettes for the Bevy 3D TV studio host.
//!
//! Visual Pack colors override these defaults when a custom pack is active.

use bevy::prelude::Color;

/// Studio theme palette applied to the table, rims, neon accents, lights, and turn ring.
#[derive(Debug, Clone, Copy)]
pub struct GameStudioTheme {
    pub bg_hex: &'static str,
    pub felt_hex: &'static str,
    pub rim_hex: &'static str,
    pub center_well_hex: &'static str,
    pub neon_primary_hex: &'static str,
    pub neon_secondary_hex: &'static str,
    pub turn_ring_hex: &'static str,
    pub key_light_hex: &'static str,
    pub label: &'static str,
}

impl GameStudioTheme {
    pub fn for_game(game_id: Option<&str>) -> Self {
        match game_id {
            Some("cabo") => Self {
                bg_hex: "#0b1e2e",
                felt_hex: "#124660",
                rim_hex: "#1d3557",
                center_well_hex: "#0a2a3b",
                neon_primary_hex: "#20d4ff",
                neon_secondary_hex: "#ffd166",
                turn_ring_hex: "#20d4ff",
                key_light_hex: "#dff6ff",
                label: "Ocean Lounge",
            },
            Some("uno") => Self {
                bg_hex: "#241046",
                felt_hex: "#6133b4",
                rim_hex: "#32145e",
                center_well_hex: "#411f84",
                neon_primary_hex: "#ffb703",
                neon_secondary_hex: "#ff4d8d",
                turn_ring_hex: "#ffb703",
                key_light_hex: "#fff4d6",
                label: "Pop Arcade",
            },
            Some("flip7") => Self {
                bg_hex: "#0c2b26",
                felt_hex: "#165c4f",
                rim_hex: "#113d35",
                center_well_hex: "#0d3d34",
                neon_primary_hex: "#2ee59d",
                neon_secondary_hex: "#ffd166",
                turn_ring_hex: "#2ee59d",
                key_light_hex: "#e2fff3",
                label: "Emerald Casino",
            },
            Some("flip7-vengeance") => Self {
                bg_hex: "#2b0f18",
                felt_hex: "#661e30",
                rim_hex: "#3b101b",
                center_well_hex: "#45111e",
                neon_primary_hex: "#ff6b35",
                neon_secondary_hex: "#ffd166",
                turn_ring_hex: "#ff6b35",
                key_light_hex: "#ffe4d6",
                label: "Crimson Duel",
            },
            Some("nope") => Self {
                bg_hex: "#1b172e",
                felt_hex: "#432866",
                rim_hex: "#24183a",
                center_well_hex: "#2d1a47",
                neon_primary_hex: "#ef476f",
                neon_secondary_hex: "#06d6a0",
                turn_ring_hex: "#ef476f",
                key_light_hex: "#ffe3ec",
                label: "Neon Bluff",
            },
            Some("skyjo") => Self {
                bg_hex: "#112a3d",
                felt_hex: "#236888",
                rim_hex: "#174257",
                center_well_hex: "#154961",
                neon_primary_hex: "#56cfe1",
                neon_secondary_hex: "#90e0ef",
                turn_ring_hex: "#56cfe1",
                key_light_hex: "#e6faff",
                label: "Sky Terrace",
            },
            Some("exploding-kittens") => Self {
                bg_hex: "#2a120d",
                felt_hex: "#732c16",
                rim_hex: "#3d160b",
                center_well_hex: "#4d1b0c",
                neon_primary_hex: "#ff9f1c",
                neon_secondary_hex: "#ff4d6d",
                turn_ring_hex: "#ff9f1c",
                key_light_hex: "#ffeed6",
                label: "Hazard Room",
            },
            Some("wizard") => Self {
                bg_hex: "#131338",
                felt_hex: "#2d2878",
                rim_hex: "#1b184a",
                center_well_hex: "#1e1b52",
                neon_primary_hex: "#b197fc",
                neon_secondary_hex: "#ffd166",
                turn_ring_hex: "#b197fc",
                key_light_hex: "#ece6ff",
                label: "Starlight Hall",
            },
            _ => Self {
                bg_hex: "#14102b",
                felt_hex: "#282159",
                rim_hex: "#1c1642",
                center_well_hex: "#1a143e",
                neon_primary_hex: "#00d4ff",
                neon_secondary_hex: "#ff4d8d",
                turn_ring_hex: "#00d4ff",
                key_light_hex: "#eef2ff",
                label: "Studio Hub",
            },
        }
    }
}

pub fn parse_hex_color(hex: &str, fallback: Color) -> Color {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return fallback;
    }
    let Ok(r) = u8::from_str_radix(&clean[0..2], 16) else {
        return fallback;
    };
    let Ok(g) = u8::from_str_radix(&clean[2..4], 16) else {
        return fallback;
    };
    let Ok(b) = u8::from_str_radix(&clean[4..6], 16) else {
        return fallback;
    };
    Color::srgb_u8(r, g, b)
}
