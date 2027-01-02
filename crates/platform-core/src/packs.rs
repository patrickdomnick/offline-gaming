use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Declares one moddable card slot key for a game (used by Visual Pack docs and editors).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardKeySpec {
    pub key: String,
    pub label: String,
    pub category: String,
}

impl CardKeySpec {
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        category: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            category: category.into(),
        }
    }
}

/// Optional palette and 3D studio theme overrides loaded from `theme.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisualPackTheme {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg_primary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg_secondary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_primary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_secondary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_gold: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_primary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_muted: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table_felt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spotlight_tint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_radius_px: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
}

/// Optional display text and localization overrides loaded from `strings.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisualPackStrings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tagline: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_labels: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_subtitles: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ui_strings: BTreeMap<String, String>,
}

/// Public summary of an installed zero-code Visual Pack served by the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisualPackSummary {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default = "default_pack_version")]
    pub version: String,
    #[serde(default)]
    pub description: String,
    /// Optional target game ID (`"*"` or `None` means compatible with any game).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_id: Option<String>,
    /// Map of `card_key` -> server-relative URL (e.g. `"/packs/my-pack/cards/red_7.png"`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cards: BTreeMap<String, String>,
    /// Map of `sfx_key` -> server-relative audio URL (e.g. `"/packs/my-pack/sfx/button_tap.wav"`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sfx: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub css_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<VisualPackTheme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strings: Option<VisualPackStrings>,
    /// IDs of bundled read-only rule presets loaded from `presets/*.json`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preset_ids: Vec<String>,
    /// Monotonic host revision bumped whenever packs are reloaded, imported, or deleted.
    #[serde(default)]
    pub revision: u64,
}

fn default_pack_version() -> String {
    "1.0.0".to_owned()
}
