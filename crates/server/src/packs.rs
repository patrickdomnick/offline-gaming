use platform_core::{
    GameDescriptor, RulePreset, VisualPackStrings, VisualPackSummary, VisualPackTheme,
    validate_rules_against_schema,
};
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, RwLock};
use thiserror::Error;
use zip::ZipArchive;

/// Maximum accepted `.zip` archive size (25 MiB).
pub const MAX_PACK_ZIP_BYTES: usize = 25 * 1024 * 1024;
/// Maximum total extracted size across all entries in a pack `.zip` (64 MiB).
pub const MAX_PACK_EXTRACTED_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum number of files permitted in a single Visual Pack.
pub const MAX_PACK_FILES: usize = 512;

const ALLOWED_EXTENSIONS: &[&str] = &[
    "json", "png", "webp", "svg", "jpg", "jpeg", "wav", "ogg", "mp3", "woff2", "css",
];

const IMAGE_EXTENSIONS: &[&str] = &["png", "webp", "svg", "jpg", "jpeg"];
const AUDIO_EXTENSIONS: &[&str] = &["wav", "ogg", "mp3"];

#[derive(Debug, Error)]
pub enum PackError {
    #[error("invalid visual pack: {0}")]
    Invalid(String),
    #[error("visual pack '{0}' not found")]
    NotFound(String),
    #[error("visual pack exceeds safety limit: {0}")]
    TooLarge(String),
    #[error("visual pack I/O error: {0}")]
    Io(String),
}

#[derive(Debug, Clone, serde::Deserialize)]
struct PackManifestFile {
    id: String,
    name: String,
    #[serde(default)]
    author: String,
    #[serde(default = "default_version")]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    game_id: Option<String>,
}

fn default_version() -> String {
    "1.0.0".to_owned()
}

#[derive(Debug, Clone)]
struct LoadedPack {
    summary: VisualPackSummary,
    dir: PathBuf,
    presets: Vec<RulePreset>,
}

#[derive(Debug)]
struct PackStoreInner {
    packs_dir: Option<PathBuf>,
    packs: BTreeMap<String, LoadedPack>,
    revision: u64,
}

impl Default for PackStoreInner {
    fn default() -> Self {
        Self {
            packs_dir: None,
            packs: BTreeMap::new(),
            revision: 1,
        }
    }
}

/// Thread-safe loader, validator, sandboxed `.zip` importer, and asset store for zero-code Visual Packs.
#[derive(Clone, Default)]
pub struct PackStore {
    inner: Arc<RwLock<PackStoreInner>>,
}

impl PackStore {
    /// Loads all valid packs from `packs_dir` (creating nothing on disk until an import occurs).
    pub fn load(packs_dir: Option<PathBuf>, catalog: &[GameDescriptor]) -> Self {
        let store = Self {
            inner: Arc::new(RwLock::new(PackStoreInner {
                packs_dir,
                packs: BTreeMap::new(),
                revision: 1,
            })),
        };
        if let Err(err) = store.reload(catalog) {
            tracing::warn!(error = %err, "Initial visual pack scan returned an error");
        }
        store
    }

    pub fn packs_dir(&self) -> Option<PathBuf> {
        self.read_inner().packs_dir.clone()
    }

    /// Re-scans the host `packs/` directory for newly added, edited, or removed packs.
    pub fn reload(&self, catalog: &[GameDescriptor]) -> Result<Vec<VisualPackSummary>, PackError> {
        let dir = self.read_inner().packs_dir.clone();
        let mut loaded = BTreeMap::new();

        if let Some(root) = dir
            && root.is_dir()
        {
            let entries = std::fs::read_dir(&root).map_err(|e| PackError::Io(e.to_string()))?;
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                match load_pack_from_dir(&path, catalog) {
                    Ok(pack) => {
                        loaded.insert(pack.summary.id.clone(), pack);
                    }
                    Err(err) => {
                        tracing::warn!(
                            path = %path.display(),
                            error = %err,
                            "Skipping invalid visual pack directory"
                        );
                    }
                }
            }
        }

        let mut inner = self.write_inner();
        inner.revision = inner.revision.saturating_add(1);
        let rev = inner.revision;
        for pack in loaded.values_mut() {
            pack.summary.revision = rev;
        }
        let summaries: Vec<VisualPackSummary> =
            loaded.values().map(|p| p.summary.clone()).collect();
        inner.packs = loaded;
        Ok(summaries)
    }

    /// Returns the current monotonic pack-store revision.
    pub fn revision(&self) -> u64 {
        self.read_inner().revision
    }

    pub fn list_summaries(&self) -> Vec<VisualPackSummary> {
        self.read_inner()
            .packs
            .values()
            .map(|p| p.summary.clone())
            .collect()
    }

    pub fn get_summary(&self, pack_id: &str) -> Option<VisualPackSummary> {
        self.read_inner()
            .packs
            .get(pack_id)
            .map(|p| p.summary.clone())
    }

    pub fn bundled_presets(&self) -> Vec<RulePreset> {
        self.read_inner()
            .packs
            .values()
            .flat_map(|p| p.presets.iter().cloned())
            .collect()
    }

    /// Reads an asset file strictly inside the specified pack directory with traversal guards.
    pub fn read_asset(&self, pack_id: &str, rel_path: &str) -> Option<(Vec<u8>, &'static str)> {
        if !is_valid_pack_id(pack_id) || !is_safe_rel_path(rel_path) {
            return None;
        }
        let ext = extension_lower(rel_path)?;
        if !ALLOWED_EXTENSIONS.contains(&ext.as_str()) {
            return None;
        }

        let pack_dir = self.read_inner().packs.get(pack_id)?.dir.clone();
        let canon_root = pack_dir.canonicalize().ok()?;
        let candidate = pack_dir.join(rel_path);
        let canon_file = candidate.canonicalize().ok()?;
        if !canon_file.starts_with(&canon_root) || !canon_file.is_file() {
            return None;
        }
        let bytes = std::fs::read(&canon_file).ok()?;
        if ext == "svg" && validate_svg(&bytes).is_err() {
            return None;
        }
        if ext == "css" && validate_css(&bytes).is_err() {
            return None;
        }
        Some((bytes, content_type_for_ext(&ext)))
    }

    /// Validates, safely extracts, and registers a `.zip` Visual Pack archive.
    pub fn import_zip(
        &self,
        zip_bytes: &[u8],
        catalog: &[GameDescriptor],
    ) -> Result<VisualPackSummary, PackError> {
        if zip_bytes.len() > MAX_PACK_ZIP_BYTES {
            return Err(PackError::TooLarge(format!(
                "archive is {} bytes (max {MAX_PACK_ZIP_BYTES})",
                zip_bytes.len()
            )));
        }
        let Some(packs_dir) = self.read_inner().packs_dir.clone() else {
            return Err(PackError::Io(
                "packs directory is not configured".to_owned(),
            ));
        };
        std::fs::create_dir_all(&packs_dir).map_err(|e| PackError::Io(e.to_string()))?;

        let cursor = Cursor::new(zip_bytes);
        let mut archive = ZipArchive::new(cursor)
            .map_err(|e| PackError::Invalid(format!("invalid zip archive: {e}")))?;
        archive
            .validate_header_consistency()
            .map_err(|e| PackError::Invalid(format!("zip header mismatch: {e}")))?;

        let mut file_entries: Vec<(String, Vec<u8>)> = Vec::new();
        let mut total_bytes: u64 = 0;

        for idx in 0..archive.len() {
            let mut entry = archive
                .by_index(idx)
                .map_err(|e| PackError::Invalid(format!("zip entry error: {e}")))?;

            if entry.is_symlink() {
                return Err(PackError::Invalid(
                    "symlinks are forbidden in visual packs".to_owned(),
                ));
            }
            if entry.is_dir() {
                continue;
            }
            if file_entries.len() >= MAX_PACK_FILES {
                return Err(PackError::TooLarge(format!(
                    "archive exceeds {MAX_PACK_FILES} files"
                )));
            }

            let raw_name = entry
                .name()
                .map_err(|e| PackError::Invalid(format!("invalid entry name: {e}")))?
                .replace('\\', "/");
            if raw_name.starts_with("__MACOSX/") || raw_name.ends_with(".DS_Store") {
                continue;
            }
            if !is_safe_rel_path(&raw_name) {
                return Err(PackError::Invalid(format!(
                    "unsafe path '{raw_name}' in archive"
                )));
            }

            let remaining = MAX_PACK_EXTRACTED_BYTES.saturating_sub(total_bytes);
            let mut limited = entry.by_ref().take(remaining.saturating_add(1));
            let mut buf = Vec::new();
            limited
                .read_to_end(&mut buf)
                .map_err(|e| PackError::Invalid(format!("failed reading '{raw_name}': {e}")))?;
            total_bytes = total_bytes.saturating_add(buf.len() as u64);
            if total_bytes > MAX_PACK_EXTRACTED_BYTES {
                return Err(PackError::TooLarge(format!(
                    "extracted contents exceed {MAX_PACK_EXTRACTED_BYTES} bytes"
                )));
            }

            file_entries.push((raw_name, buf));
        }

        if file_entries.is_empty() {
            return Err(PackError::Invalid("archive contains no files".to_owned()));
        }

        // Unwrap an optional single top-level folder (e.g. `my-pack/pack.json`).
        let stripped = unwrap_single_root(file_entries);

        // Validate extensions, paths, SVGs, CSS, and find pack.json before writing to disk.
        let mut manifest_bytes: Option<&[u8]> = None;
        for (rel_path, bytes) in &stripped {
            if !is_safe_rel_path(rel_path) {
                return Err(PackError::Invalid(format!("unsafe path '{rel_path}'")));
            }
            let Some(ext) = extension_lower(rel_path) else {
                return Err(PackError::Invalid(format!(
                    "file '{rel_path}' must have an allowed extension"
                )));
            };
            if !ALLOWED_EXTENSIONS.contains(&ext.as_str()) {
                return Err(PackError::Invalid(format!(
                    "unsupported file extension '.{ext}' in '{rel_path}'"
                )));
            }
            if ext == "svg" {
                validate_svg(bytes)?;
            } else if ext == "css" {
                validate_css(bytes)?;
            }
            if rel_path == "pack.json" {
                manifest_bytes = Some(bytes.as_slice());
            }
        }

        let manifest_raw = manifest_bytes
            .ok_or_else(|| PackError::Invalid("archive is missing pack.json at root".to_owned()))?;
        let manifest: PackManifestFile = serde_json::from_slice(manifest_raw)
            .map_err(|e| PackError::Invalid(format!("invalid pack.json: {e}")))?;
        validate_manifest(&manifest, catalog)?;

        // Write into a staging sibling folder, validate cleanly via load_pack_from_dir, then swap.
        let stage_dir = packs_dir.join(format!(".staging-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&stage_dir).map_err(|e| PackError::Io(e.to_string()))?;

        let write_result = (|| -> Result<(), PackError> {
            for (rel_path, bytes) in stripped {
                let target = stage_dir.join(&rel_path);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| PackError::Io(e.to_string()))?;
                }
                std::fs::write(&target, bytes).map_err(|e| PackError::Io(e.to_string()))?;
            }
            // Full validation pass on the staged folder.
            let _ = load_pack_from_dir(&stage_dir, catalog)?;
            Ok(())
        })();

        if let Err(err) = write_result {
            let _ = std::fs::remove_dir_all(&stage_dir);
            return Err(err);
        }

        let dest_dir = packs_dir.join(&manifest.id);
        let backup_dir = packs_dir.join(format!(".backup-{}", uuid::Uuid::new_v4().simple()));
        let had_existing = dest_dir.exists();
        if had_existing && let Err(e) = std::fs::rename(&dest_dir, &backup_dir) {
            let _ = std::fs::remove_dir_all(&stage_dir);
            return Err(PackError::Io(e.to_string()));
        }

        if let Err(e) = std::fs::rename(&stage_dir, &dest_dir) {
            if had_existing {
                let _ = std::fs::rename(&backup_dir, &dest_dir);
            }
            let _ = std::fs::remove_dir_all(&stage_dir);
            return Err(PackError::Io(e.to_string()));
        }
        if had_existing {
            let _ = std::fs::remove_dir_all(&backup_dir);
        }

        let mut loaded = load_pack_from_dir(&dest_dir, catalog)?;
        let mut inner = self.write_inner();
        inner.revision = inner.revision.saturating_add(1);
        loaded.summary.revision = inner.revision;
        let summary = loaded.summary.clone();
        inner.packs.insert(summary.id.clone(), loaded);
        Ok(summary)
    }

    pub fn delete_pack(&self, pack_id: &str) -> Result<(), PackError> {
        if !is_valid_pack_id(pack_id) {
            return Err(PackError::Invalid("invalid pack id".to_owned()));
        }
        let dir = {
            let mut inner = self.write_inner();
            let Some(removed) = inner.packs.remove(pack_id) else {
                return Err(PackError::NotFound(pack_id.to_owned()));
            };
            inner.revision = inner.revision.saturating_add(1);
            removed.dir
        };
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| PackError::Io(e.to_string()))?;
        }
        Ok(())
    }

    fn read_inner(&self) -> std::sync::RwLockReadGuard<'_, PackStoreInner> {
        self.inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write_inner(&self) -> std::sync::RwLockWriteGuard<'_, PackStoreInner> {
        self.inner
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Computes a fast deterministic FNV-1a fingerprint of all files under `dir`
/// (relative path, size, and modified timestamp) for lightweight `--watch-packs` polling.
pub fn compute_dir_fingerprint(dir: &Path) -> u64 {
    let mut entries: Vec<(String, u64, u128)> = Vec::new();
    collect_fingerprint_entries(dir, dir, &mut entries);
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for (rel, len, mtime) in entries {
        for b in rel.bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        for b in len.to_le_bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        for b in mtime.to_le_bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

fn collect_fingerprint_entries(root: &Path, dir: &Path, out: &mut Vec<(String, u64, u128)>) {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_fingerprint_entries(root, &path, out);
        } else if let Ok(meta) = entry.metadata() {
            let rel = path
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            out.push((rel, meta.len(), mtime));
        }
    }
}

fn load_pack_from_dir(dir: &Path, catalog: &[GameDescriptor]) -> Result<LoadedPack, PackError> {
    let manifest_path = dir.join("pack.json");
    let raw = std::fs::read(&manifest_path)
        .map_err(|e| PackError::Invalid(format!("missing readable pack.json: {e}")))?;
    let manifest: PackManifestFile = serde_json::from_slice(&raw)
        .map_err(|e| PackError::Invalid(format!("invalid pack.json: {e}")))?;
    validate_manifest(&manifest, catalog)?;

    let id = manifest.id.clone();

    // Cards: cards/<key>.{png,webp,svg,jpg,jpeg}
    let mut cards = BTreeMap::new();
    let cards_dir = dir.join("cards");
    if cards_dir.is_dir() {
        for entry in std::fs::read_dir(&cards_dir)
            .map_err(|e| PackError::Io(e.to_string()))?
            .flatten()
        {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let Some(ext) = extension_lower(file_name) else {
                continue;
            };
            if !IMAGE_EXTENSIONS.contains(&ext.as_str()) {
                continue;
            }
            if ext == "svg" {
                let bytes = std::fs::read(&path).map_err(|e| PackError::Io(e.to_string()))?;
                validate_svg(&bytes)?;
            }
            let key = Path::new(file_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_owned();
            if !key.is_empty() {
                cards.insert(key, format!("/packs/{id}/cards/{file_name}"));
            }
        }
    }

    // SFX: sfx/<cue>.{wav,ogg,mp3}
    let mut sfx = BTreeMap::new();
    let sfx_dir = dir.join("sfx");
    if sfx_dir.is_dir() {
        for entry in std::fs::read_dir(&sfx_dir)
            .map_err(|e| PackError::Io(e.to_string()))?
            .flatten()
        {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let Some(ext) = extension_lower(file_name) else {
                continue;
            };
            if !AUDIO_EXTENSIONS.contains(&ext.as_str()) {
                continue;
            }
            let key = Path::new(file_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_owned();
            if !key.is_empty() {
                sfx.insert(key, format!("/packs/{id}/sfx/{file_name}"));
            }
        }
    }

    // Optional backdrop, font, css
    let backdrop_url = find_first_asset(dir, "backdrop", IMAGE_EXTENSIONS, &id)?;
    let font_url = if dir.join("font.woff2").is_file() {
        Some(format!("/packs/{id}/font.woff2"))
    } else {
        None
    };
    let css_url = if dir.join("theme.css").is_file() {
        let css_bytes =
            std::fs::read(dir.join("theme.css")).map_err(|e| PackError::Io(e.to_string()))?;
        validate_css(&css_bytes)?;
        Some(format!("/packs/{id}/theme.css"))
    } else {
        None
    };

    // Optional theme.json
    let theme_path = dir.join("theme.json");
    let theme = if theme_path.is_file() {
        let theme_bytes = std::fs::read(&theme_path).map_err(|e| PackError::Io(e.to_string()))?;
        let parsed: VisualPackTheme = serde_json::from_slice(&theme_bytes)
            .map_err(|e| PackError::Invalid(format!("invalid theme.json: {e}")))?;
        validate_theme(&parsed)?;
        Some(parsed)
    } else {
        None
    };

    // Optional strings.json
    let strings_path = dir.join("strings.json");
    let strings = if strings_path.is_file() {
        let str_bytes = std::fs::read(&strings_path).map_err(|e| PackError::Io(e.to_string()))?;
        let parsed: VisualPackStrings = serde_json::from_slice(&str_bytes)
            .map_err(|e| PackError::Invalid(format!("invalid strings.json: {e}")))?;
        Some(parsed)
    } else {
        None
    };

    // Optional presets/*.json
    let mut presets = Vec::new();
    let mut preset_ids = Vec::new();
    let presets_dir = dir.join("presets");
    if presets_dir.is_dir() {
        for entry in std::fs::read_dir(&presets_dir)
            .map_err(|e| PackError::Io(e.to_string()))?
            .flatten()
        {
            let path = entry.path();
            if !path.is_file()
                || extension_lower(path.to_string_lossy().as_ref()).as_deref() != Some("json")
            {
                continue;
            }
            let bytes = std::fs::read(&path).map_err(|e| PackError::Io(e.to_string()))?;
            let mut preset: RulePreset = serde_json::from_slice(&bytes).map_err(|e| {
                PackError::Invalid(format!(
                    "invalid preset '{}': {e}",
                    path.file_name().and_then(|s| s.to_str()).unwrap_or("?")
                ))
            })?;
            let Some(game) = catalog.iter().find(|g| g.id == preset.game_id) else {
                continue;
            };
            validate_rules_against_schema(&game.rule_schema, &preset.values).map_err(|e| {
                PackError::Invalid(format!("preset '{}' failed validation: {e}", preset.name))
            })?;
            preset.id = format!("pack-{id}-{}", slugify(&preset.id));
            preset.built_in = true;
            preset_ids.push(preset.id.clone());
            presets.push(preset);
        }
    }

    let normalized_game_id = match manifest.game_id.as_deref() {
        Some("*") | None | Some("") => None,
        Some(other) => Some(other.to_owned()),
    };

    Ok(LoadedPack {
        summary: VisualPackSummary {
            id: manifest.id,
            name: manifest.name,
            author: manifest.author,
            version: manifest.version,
            description: manifest.description,
            game_id: normalized_game_id,
            cards,
            sfx,
            backdrop_url,
            font_url,
            css_url,
            theme,
            strings,
            preset_ids,
            revision: 0,
        },
        dir: dir.to_path_buf(),
        presets,
    })
}

fn find_first_asset(
    dir: &Path,
    stem: &str,
    exts: &[&str],
    pack_id: &str,
) -> Result<Option<String>, PackError> {
    for ext in exts {
        let name = format!("{stem}.{ext}");
        let path = dir.join(&name);
        if path.is_file() {
            if *ext == "svg" {
                let bytes = std::fs::read(&path).map_err(|e| PackError::Io(e.to_string()))?;
                validate_svg(&bytes)?;
            }
            return Ok(Some(format!("/packs/{pack_id}/{name}")));
        }
    }
    Ok(None)
}

fn validate_manifest(
    manifest: &PackManifestFile,
    catalog: &[GameDescriptor],
) -> Result<(), PackError> {
    if !is_valid_pack_id(&manifest.id) {
        return Err(PackError::Invalid(format!(
            "pack id '{}' must be 2-40 lowercase alphanumeric, '-' or '_' chars",
            manifest.id
        )));
    }
    if manifest.name.trim().is_empty() || manifest.name.len() > 64 {
        return Err(PackError::Invalid(
            "pack name must be 1-64 characters".to_owned(),
        ));
    }
    if let Some(gid) = manifest.game_id.as_deref()
        && gid != "*"
        && !gid.is_empty()
        && !catalog.iter().any(|g| g.id == gid)
    {
        return Err(PackError::Invalid(format!(
            "unknown target game_id '{gid}'"
        )));
    }
    Ok(())
}

fn validate_theme(theme: &VisualPackTheme) -> Result<(), PackError> {
    let hex_fields = [
        ("bg_primary", &theme.bg_primary),
        ("bg_secondary", &theme.bg_secondary),
        ("surface", &theme.surface),
        ("accent_primary", &theme.accent_primary),
        ("accent_secondary", &theme.accent_secondary),
        ("accent_gold", &theme.accent_gold),
        ("text_primary", &theme.text_primary),
        ("text_muted", &theme.text_muted),
        ("table_felt", &theme.table_felt),
        ("spotlight_tint", &theme.spotlight_tint),
    ];
    for (field, val) in hex_fields {
        if let Some(hex) = val
            && !is_safe_hex_color(hex)
        {
            return Err(PackError::Invalid(format!(
                "theme.json field '{field}' must be a valid hex color (#RGB, #RRGGBB, or #RRGGBBAA), got '{hex}'"
            )));
        }
    }
    if let Some(font) = &theme.font_family {
        let lower = font.to_ascii_lowercase();
        if lower.contains("url(")
            || lower.contains(';')
            || lower.contains('{')
            || lower.contains('}')
        {
            return Err(PackError::Invalid(
                "theme.json font_family contains disallowed characters".to_owned(),
            ));
        }
    }
    Ok(())
}

fn is_safe_hex_color(s: &str) -> bool {
    let Some(hex) = s.strip_prefix('#') else {
        return false;
    };
    matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

/// Rejects active/external content inside SVG assets to keep offline LAN clients safe.
pub fn validate_svg(bytes: &[u8]) -> Result<(), PackError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| PackError::Invalid("SVG asset must be valid UTF-8".to_owned()))?;
    let lower = text.to_ascii_lowercase();
    for forbidden in [
        "<script",
        "<foreignobject",
        "javascript:",
        "vbscript:",
        "data:text/html",
        "http://",
        "https://",
        "@import",
    ] {
        // Allow XML SVG namespace and XLink namespace declarations.
        if forbidden == "http://" && contains_disallowed_http(&lower) {
            return Err(PackError::Invalid(
                "SVG contains forbidden external http:// reference".to_owned(),
            ));
        }
        if forbidden != "http://" && lower.contains(forbidden) {
            return Err(PackError::Invalid(format!(
                "SVG contains forbidden token '{forbidden}'"
            )));
        }
    }
    // Block inline event handlers such as onload=, onclick=, onerror=.
    for token in lower.split(|c: char| c.is_whitespace() || c == '<' || c == '>' || c == '/') {
        if token.starts_with("on") && token.contains('=') {
            return Err(PackError::Invalid(format!(
                "SVG contains forbidden event handler '{token}'"
            )));
        }
    }
    Ok(())
}

fn contains_disallowed_http(lower: &str) -> bool {
    let mut rest = lower;
    while let Some(pos) = rest.find("http://") {
        let after = &rest[pos..];
        let allowed = after.starts_with("http://www.w3.org/2000/svg")
            || after.starts_with("http://www.w3.org/1999/xlink");
        if !allowed {
            return true;
        }
        rest = &after["http://".len()..];
    }
    false
}

/// Rejects external fetches, `@import`, and script vectors inside optional `theme.css`.
pub fn validate_css(bytes: &[u8]) -> Result<(), PackError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| PackError::Invalid("theme.css must be valid UTF-8".to_owned()))?;
    let lower = text.to_ascii_lowercase();
    for forbidden in [
        "http://",
        "https://",
        "@import",
        "javascript:",
        "expression(",
        "data:text/html",
    ] {
        if lower.contains(forbidden) {
            return Err(PackError::Invalid(format!(
                "theme.css contains forbidden token '{forbidden}'"
            )));
        }
    }
    Ok(())
}

fn unwrap_single_root(entries: Vec<(String, Vec<u8>)>) -> Vec<(String, Vec<u8>)> {
    if entries.iter().any(|(p, _)| p == "pack.json") {
        return entries;
    }
    let mut root_prefix: Option<String> = None;
    for (p, _) in &entries {
        let Some((first, _)) = p.split_once('/') else {
            return entries;
        };
        match &root_prefix {
            None => root_prefix = Some(format!("{first}/")),
            Some(prefix) if p.starts_with(prefix) => {}
            _ => return entries,
        }
    }
    let Some(prefix) = root_prefix else {
        return entries;
    };
    entries
        .into_iter()
        .map(|(p, b)| (p.strip_prefix(&prefix).unwrap_or(&p).to_owned(), b))
        .collect()
}

pub fn is_valid_pack_id(id: &str) -> bool {
    (2..=40).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && !id.starts_with('-')
        && !id.starts_with('_')
}

fn is_safe_rel_path(path: &str) -> bool {
    if path.is_empty() || path.contains('\0') || path.starts_with('/') || path.starts_with('\\') {
        return false;
    }
    Path::new(path)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
}

fn extension_lower(path: &str) -> Option<String> {
    Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
}

fn content_type_for_ext(ext: &str) -> &'static str {
    match ext {
        "json" => "application/json",
        "png" => "image/png",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "jpg" | "jpeg" => "image/jpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp3" => "audio/mpeg",
        "woff2" => "font/woff2",
        "css" => "text/css; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn slugify(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 24 {
            break;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "preset".to_owned()
    } else {
        trimmed.to_owned()
    }
}
