use directories::ProjectDirs;
use platform_core::{GameDescriptor, RulePreset, RuleValue, validate_rules_against_schema};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum PresetError {
    #[error("{0}")]
    Invalid(String),
    #[error("preset '{0}' not found")]
    NotFound(String),
    #[error("built-in presets cannot be deleted")]
    CannotDeleteBuiltIn,
    #[error("failed to persist presets: {0}")]
    Io(String),
}

/// Thread-safe (owned under the room mutex) store for user-saved rule presets.
#[derive(Debug)]
pub struct PresetStore {
    file_path: Option<PathBuf>,
    custom_presets: Vec<RulePreset>,
}

impl PresetStore {
    pub fn load(data_dir: Option<PathBuf>) -> Self {
        let file_path = resolve_presets_path(data_dir);
        let custom_presets = match &file_path {
            Some(path) => load_from_file(path),
            None => {
                tracing::warn!(
                    "No writable config directory resolved; presets will stay in-memory"
                );
                Vec::new()
            }
        };
        Self {
            file_path,
            custom_presets,
        }
    }

    pub fn all_presets(&self, catalog: &[GameDescriptor]) -> Vec<RulePreset> {
        let mut all = Vec::new();
        for game in catalog {
            all.extend(game.built_in_presets.iter().cloned());
        }
        all.extend(self.custom_presets.iter().cloned());
        all
    }

    pub fn find_preset(&self, preset_id: &str, catalog: &[GameDescriptor]) -> Option<RulePreset> {
        for game in catalog {
            if let Some(found) = game.built_in_presets.iter().find(|p| p.id == preset_id) {
                return Some(found.clone());
            }
        }
        self.custom_presets
            .iter()
            .find(|p| p.id == preset_id)
            .cloned()
    }

    pub fn create_preset(
        &mut self,
        game: &GameDescriptor,
        name: String,
        description: String,
        values: BTreeMap<String, RuleValue>,
    ) -> Result<RulePreset, PresetError> {
        let clean_name = sanitize_preset_name(&name)?;
        let clean_desc = sanitize_preset_description(&description);

        validate_rules_against_schema(&game.rule_schema, &values).map_err(PresetError::Invalid)?;

        let slug = slugify(&clean_name);
        let short_id = Uuid::new_v4().simple().to_string();
        let id = format!("custom-{slug}-{}", &short_id[..8]);

        let preset = RulePreset {
            id,
            game_id: game.id.clone(),
            name: clean_name,
            description: clean_desc,
            built_in: false,
            values,
        };

        self.custom_presets.push(preset.clone());
        if let Err(err) = self.persist() {
            self.custom_presets.pop();
            return Err(err);
        }

        Ok(preset)
    }

    pub fn delete_preset(
        &mut self,
        preset_id: &str,
        catalog: &[GameDescriptor],
    ) -> Result<(), PresetError> {
        let is_built_in = catalog
            .iter()
            .flat_map(|g| g.built_in_presets.iter())
            .any(|p| p.id == preset_id);
        if is_built_in {
            return Err(PresetError::CannotDeleteBuiltIn);
        }

        let Some(pos) = self.custom_presets.iter().position(|p| p.id == preset_id) else {
            return Err(PresetError::NotFound(preset_id.to_owned()));
        };

        let removed = self.custom_presets.remove(pos);
        if let Err(err) = self.persist() {
            self.custom_presets.insert(pos, removed);
            return Err(err);
        }

        Ok(())
    }

    fn persist(&self) -> Result<(), PresetError> {
        let Some(path) = &self.file_path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| PresetError::Io(e.to_string()))?;
        }
        let json = serde_json::to_vec_pretty(&self.custom_presets)
            .map_err(|e| PresetError::Io(e.to_string()))?;

        // Write atomically via sibling temp file so partial writes cannot corrupt presets.json.
        let tmp_name = format!(".presets.{}.tmp", Uuid::new_v4().simple());
        let tmp_path = path.with_file_name(tmp_name);
        std::fs::write(&tmp_path, json).map_err(|e| PresetError::Io(e.to_string()))?;
        if let Err(err) = std::fs::rename(&tmp_path, path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(PresetError::Io(err.to_string()));
        }
        Ok(())
    }
}

fn resolve_presets_path(data_dir: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(dir) = data_dir {
        return Some(dir.join("presets.json"));
    }
    ProjectDirs::from("dev", "offlinegaming", "offline-gaming")
        .map(|dirs| dirs.config_dir().join("presets.json"))
}

fn load_from_file(path: &PathBuf) -> Vec<RulePreset> {
    let raw = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(err) => {
            tracing::warn!(path = %path.display(), error = %err, "Failed to read presets.json");
            return Vec::new();
        }
    };

    let parsed: Vec<RulePreset> = match serde_json::from_str(&raw) {
        Ok(list) => list,
        Err(err) => {
            tracing::warn!(path = %path.display(), error = %err, "Ignoring corrupt presets.json");
            return Vec::new();
        }
    };

    let mut seen = HashSet::new();
    parsed
        .into_iter()
        .filter(|p| !p.built_in && !p.id.trim().is_empty() && seen.insert(p.id.clone()))
        .collect()
}

fn sanitize_preset_name(raw: &str) -> Result<String, PresetError> {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect();
    let trimmed = cleaned.trim().to_owned();
    if trimmed.is_empty() {
        return Err(PresetError::Invalid("preset name cannot be empty".into()));
    }
    Ok(trimmed)
}

fn sanitize_preset_description(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn slugify(name: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
        if slug.len() >= 20 {
            break;
        }
    }
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        "rules".to_owned()
    } else {
        trimmed.to_owned()
    }
}
