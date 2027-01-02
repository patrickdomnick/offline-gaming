//! Persisted global graphics & multi-channel audio settings for the desktop Bevy TV host.

use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const SETTINGS_FILENAME: &str = "host-settings.json";

#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HostSettings {
    pub master_muted: bool,
    pub sfx_volume: f32,
    pub ambience_volume: f32,
    pub narrator_enabled: bool,
    pub shadows_enabled: bool,
    pub bloom_enabled: bool,
    pub camera_follow_active: bool,
    pub reduced_motion: bool,
}

impl Default for HostSettings {
    fn default() -> Self {
        Self {
            master_muted: false,
            sfx_volume: 0.85,
            ambience_volume: 0.25,
            narrator_enabled: true,
            shadows_enabled: true,
            bloom_enabled: true,
            camera_follow_active: true,
            reduced_motion: false,
        }
    }
}

impl HostSettings {
    fn settings_path() -> PathBuf {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(SETTINGS_FILENAME)
    }

    pub fn load() -> Self {
        let path = Self::settings_path();
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|txt| serde_json::from_str::<Self>(&txt).ok())
            .map(Self::clamped)
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = Self::settings_path();
        if let Ok(json) = serde_json::to_string_pretty(&self.clone().clamped()) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn clamped(mut self) -> Self {
        self.sfx_volume = self.sfx_volume.clamp(0.0, 1.0);
        self.ambience_volume = self.ambience_volume.clamp(0.0, 1.0);
        self
    }

    pub fn effective_sfx_volume(&self) -> f32 {
        if self.master_muted {
            0.0
        } else {
            self.sfx_volume.clamp(0.0, 1.0)
        }
    }

    pub fn effective_ambience_volume(&self) -> f32 {
        if self.master_muted {
            0.0
        } else {
            self.ambience_volume.clamp(0.0, 1.0)
        }
    }

    pub fn effective_narrator_volume(&self) -> f32 {
        if self.master_muted || !self.narrator_enabled {
            0.0
        } else {
            0.75
        }
    }
}
