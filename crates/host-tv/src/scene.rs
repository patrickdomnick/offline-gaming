use crate::bridge::{LatestTvState, ServerBridge};
use crate::graphics::{GraphicsSettings, GraphicsTier, apply_camera_tier};
use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, Image, ImageFormat, ImageSampler, ImageType};
use bevy::light::GlobalAmbientLight;
use bevy::prelude::*;
use platform_core::{
    AvatarId, PlayerId, SceneCard, SeatCardLayout, TableSceneSpec, TvSnapshot, VisualPackSummary,
};
use std::collections::{HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub const TABLE_SURFACE_Y: f32 = 0.65;
pub const TABLE_RADIUS_X: f32 = 5.40;
pub const TABLE_RADIUS_Z: f32 = 4.20;
pub const AVATAR_RING_RADIUS_X: f32 = 6.25;
pub const AVATAR_RING_RADIUS_Z: f32 = 5.05;
pub const CARD_RING_RADIUS_X: f32 = 3.70;
pub const CARD_RING_RADIUS_Z: f32 = 2.85;
pub const CARD_WIDTH: f32 = 0.56;
pub const CARD_HEIGHT: f32 = 0.028;
pub const CARD_LENGTH: f32 = 0.84;

pub const DEFAULT_TABLE_FELT_COLOR: Color = Color::srgb(0.11, 0.10, 0.26);
pub const DEFAULT_SPOTLIGHT_COLOR: Color = Color::srgb(1.0, 0.92, 0.72);
pub const DEFAULT_KEY_LIGHT_COLOR: Color = Color::srgb(1.0, 0.94, 0.86);
const HIGHLIGHT_PULSE_COLOR: Color = Color::srgb(1.0, 0.42, 0.30);

/// Pure geometric pose of a player seat around the elliptical studio table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeatPose {
    pub seat_index: usize,
    pub angle: f32,
    pub anchor_pos: Vec3,
    pub card_anchor_pos: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
    pub yaw: f32,
}

/// Pure geometric transform for one placed card on the 3D table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardPlacement {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

/// Logical ECS component representing a player seat totem around the studio table.
/// Always spawned in both 3D TV mode and headless `MinimalPlugins` tests.
#[derive(Component, Debug, Clone)]
pub struct SeatAvatarEntity {
    pub player_id: PlayerId,
    pub seat_index: usize,
    pub name: String,
    pub avatar_id: AvatarId,
    pub avatar_profile: platform_core::PlayerAvatar,
    pub is_active: bool,
    pub is_highlighted: bool,
    pub status_badge: Option<String>,
    pub is_bot: bool,
    pub connected: bool,
    pub anchor_pos: Vec3,
    pub yaw: f32,
}

/// Which zone a logical table card occupies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardZone {
    DrawDeck,
    DiscardPile,
    TrumpStand,
    CenterCard {
        index: usize,
    },
    PlayerSlot {
        seat_index: usize,
        slot_index: usize,
    },
}

/// Logical ECS component representing a card stack, center card, or player slot card on the table.
/// Always spawned in both 3D TV mode and headless `MinimalPlugins` tests.
#[derive(Component, Debug, Clone)]
pub struct TableCardEntity {
    pub zone: CardZone,
    pub owner_id: Option<PlayerId>,
    pub card_key: String,
    pub label: String,
    pub sublabel: Option<String>,
    pub accent_hex: String,
    pub secondary_accent_hex: Option<String>,
    pub face_up: bool,
    pub target_pos: Vec3,
    pub target_rot: Quat,
    pub target_scale: Vec3,
    pub stack_count: usize,
}

/// Cache key identifying a resolved card face or card back material for the active pack.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CardMaterialKey {
    pub pack_id: Option<String>,
    pub card_key: String,
    pub face_up: bool,
}

/// Caches Bevy texture and PBR material handles for Visual Pack PNG assets and procedural fallbacks.
#[derive(Resource, Default)]
pub struct CardMaterialCache {
    pub active_pack_id: Option<String>,
    pub active_pack_revision: u64,
    pub materials: HashMap<CardMaterialKey, Handle<StandardMaterial>>,
    pub images: HashMap<CardMaterialKey, Handle<Image>>,
}

impl CardMaterialCache {
    /// Synchronizes the cache with the active pack ID and revision. Clears cached handles whenever
    /// either the pack changes or an in-place reload bumps the pack revision.
    /// Returns `true` if the cache was invalidated and callers should refresh card materials.
    pub fn sync_active_pack(&mut self, pack_id: Option<&str>, revision: u64) -> bool {
        if self.active_pack_id.as_deref() == pack_id && self.active_pack_revision == revision {
            return false;
        }
        self.materials.clear();
        self.images.clear();
        self.active_pack_id = pack_id.map(str::to_owned);
        self.active_pack_revision = revision;
        true
    }

    pub fn len(&self) -> usize {
        self.materials.len()
    }

    pub fn is_empty(&self) -> bool {
        self.materials.is_empty()
    }

    /// Returns a cached material handle or builds one from the active Visual Pack PNG (via `load_bytes`)
    /// or a procedural fallback texture. Returns `(handle, was_cache_hit)`.
    #[allow(clippy::too_many_arguments)]
    pub fn get_or_insert_material<F>(
        &mut self,
        active_pack: Option<&VisualPackSummary>,
        card_key: &str,
        face_up: bool,
        label: &str,
        sublabel: Option<&str>,
        accent_hex: &str,
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
        load_bytes: F,
    ) -> (Handle<StandardMaterial>, bool)
    where
        F: FnOnce(&str, &str) -> Option<Vec<u8>>,
    {
        self.get_or_insert_material_ex(
            active_pack,
            card_key,
            face_up,
            label,
            sublabel,
            accent_hex,
            None,
            images,
            materials,
            load_bytes,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get_or_insert_material_ex<F>(
        &mut self,
        active_pack: Option<&VisualPackSummary>,
        card_key: &str,
        face_up: bool,
        label: &str,
        sublabel: Option<&str>,
        accent_hex: &str,
        secondary_accent_hex: Option<&str>,
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
        load_bytes: F,
    ) -> (Handle<StandardMaterial>, bool)
    where
        F: FnOnce(&str, &str) -> Option<Vec<u8>>,
    {
        let pack_id = active_pack.map(|p| p.id.clone());
        let key = CardMaterialKey {
            pack_id,
            card_key: card_key.to_owned(),
            face_up,
        };

        if let Some(existing) = self.materials.get(&key) {
            return (existing.clone(), true);
        }

        // Try loading a PNG texture override from the active Visual Pack.
        let decoded_pack_image = active_pack.and_then(|pack| {
            let rel_path = pack_card_rel_path(pack, card_key)?;
            let bytes = load_bytes(&pack.id, &rel_path)?;
            let img = decode_pack_png(&bytes);
            if img.is_none() {
                tracing::warn!(
                    pack_id = %pack.id,
                    card_key,
                    rel_path = %rel_path,
                    "Failed to decode Visual Pack PNG asset; falling back to procedural card material"
                );
            }
            img
        });

        let is_pack_texture = decoded_pack_image.is_some();
        let image = decoded_pack_image.unwrap_or_else(|| {
            if face_up {
                crate::textures::build_highres_card_face_image_ex(
                    card_key,
                    label,
                    sublabel,
                    accent_hex,
                    secondary_accent_hex,
                )
            } else {
                crate::textures::build_highres_card_back_image(accent_hex)
            }
        });

        let img_handle = images.add(image);
        let mat_handle = materials.add(StandardMaterial {
            base_color_texture: Some(img_handle.clone()),
            perceptual_roughness: if is_pack_texture { 0.34 } else { 0.32 },
            metallic: if face_up { 0.04 } else { 0.12 },
            ..default()
        });

        self.images.insert(key.clone(), img_handle);
        self.materials.insert(key, mat_handle.clone());
        (mat_handle, false)
    }
}

/// Resolved studio colors derived from the active Visual Pack's `theme.json`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedStudioTheme {
    pub table_felt: Color,
    pub spotlight_tint: Color,
    pub key_light_tint: Color,
}

impl Default for ResolvedStudioTheme {
    fn default() -> Self {
        Self {
            table_felt: DEFAULT_TABLE_FELT_COLOR,
            spotlight_tint: DEFAULT_SPOTLIGHT_COLOR,
            key_light_tint: DEFAULT_KEY_LIGHT_COLOR,
        }
    }
}

/// Tracks the currently applied studio theme so live pack switches and resets update cleanly.
#[derive(Resource, Debug, Clone, Default)]
pub struct StudioThemeState {
    pub active_pack_id: Option<String>,
    pub resolved: ResolvedStudioTheme,
    pub last_rev: u64,
}

#[derive(Component)]
pub struct StudioCamera;

#[derive(Component)]
pub struct StudioKeyLight;

#[derive(Component)]
pub struct StudioRimLight {
    pub base_intensity: f32,
}

#[derive(Component)]
pub struct ActiveSeatSpotlight {
    pub target_pos: Vec3,
}

#[derive(Component)]
pub struct TargetSpotlight;

#[derive(Component)]
pub struct TargetReticleMarker;

#[derive(Component)]
pub struct TableFeltMarker;

#[derive(Component)]
pub struct TurnDirectionRing;

#[derive(Component)]
pub struct TurnChevronMarker {
    pub index: usize,
}

#[derive(Component)]
pub struct TurnPuckMarker;

#[derive(Component)]
pub struct PendantLampMarker;

#[derive(Component)]
pub struct PendantBulbMarker;

#[derive(Component)]
pub struct DeckStackBodyMarker;

#[derive(Component)]
pub struct AvatarHaloMarker;

#[derive(Component)]
pub struct AvatarBeaconMarker;

#[derive(Component)]
pub struct AvatarBodyMarker;

#[derive(Component)]
pub struct AvatarPedestalRingMarker;

#[derive(Component)]
pub struct CardFaceCapMarker;

#[derive(Component)]
pub struct CardBackCapMarker;

#[derive(Component)]
pub struct CardVisualSlabMarker;

/// Shared procedural meshes and materials used when the 3D renderer is active.
/// Absent in headless `MinimalPlugins` mode so logical entity sync never requires a GPU.
#[derive(Resource)]
pub struct StudioAssets {
    pub pedestal_mesh: Handle<Mesh>,
    pub pedestal_ring_mesh: Handle<Mesh>,
    pub body_mesh: Handle<Mesh>,
    pub head_mesh: Handle<Mesh>,
    pub bot_visor_mesh: Handle<Mesh>,
    pub halo_mesh: Handle<Mesh>,
    pub beacon_mesh: Handle<Mesh>,
    pub card_slab_mesh: Handle<Mesh>,
    pub card_cap_mesh: Handle<Mesh>,
    pub card_edge_mat: Handle<StandardMaterial>,
    pub card_back_mat: Handle<StandardMaterial>,
    pub card_unknown_face_mat: Handle<StandardMaterial>,
    pub table_felt_mat: Handle<StandardMaterial>,
    pub center_well_mat: Handle<StandardMaterial>,
    pub neon_primary_mat: Handle<StandardMaterial>,
    pub neon_secondary_mat: Handle<StandardMaterial>,
    pub dark_chrome_mat: Handle<StandardMaterial>,
    pub bot_visor_mat: Handle<StandardMaterial>,
    pub halo_active_mat: Handle<StandardMaterial>,
    pub halo_idle_mat: Handle<StandardMaterial>,
    pub beacon_mat: Handle<StandardMaterial>,
}

/// Decodes raw PNG bytes into a Bevy [`Image`] suitable for 3D card faces/backs.
/// Returns `None` gracefully on empty or invalid bytes.
pub fn decode_pack_png(bytes: &[u8]) -> Option<Image> {
    if bytes.is_empty() {
        return None;
    }
    Image::from_buffer(
        bytes,
        ImageType::Format(ImageFormat::Png),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::default(),
    )
    .ok()
}

/// Extracts a safe pack-relative PNG path (e.g. `"cards/red_7.png"`) from a server pack URL
/// (e.g. `"/packs/my-pack/cards/red_7.png"`). Returns `None` for non-matching or non-PNG entries.
pub fn pack_card_rel_path(pack: &VisualPackSummary, card_key: &str) -> Option<String> {
    let url = pack.cards.get(card_key)?;
    let prefix = format!("/packs/{}/", pack.id);
    let rel = url.strip_prefix(&prefix)?;
    if rel.is_empty() || rel.contains("..") || rel.starts_with('/') {
        return None;
    }
    rel.to_ascii_lowercase()
        .ends_with(".png")
        .then(|| rel.to_owned())
}

/// Parses a `#RGB`, `#RRGGBB`, or `#RRGGBBAA` hex color string into a Bevy sRGB [`Color`].
pub fn parse_hex_color(raw: &str) -> Option<Color> {
    let hex = raw.trim().strip_prefix('#')?;
    let parse_pair = |s: &str| u8::from_str_radix(s, 16).ok();
    match hex.len() {
        3 => {
            let mut chars = hex.chars();
            let expand = |c: char| -> Option<u8> { Some((c.to_digit(16)? as u8) * 17) };
            let r = expand(chars.next()?)?;
            let g = expand(chars.next()?)?;
            let b = expand(chars.next()?)?;
            Some(Color::srgb_u8(r, g, b))
        }
        6 => {
            let r = parse_pair(&hex[0..2])?;
            let g = parse_pair(&hex[2..4])?;
            let b = parse_pair(&hex[4..6])?;
            Some(Color::srgb_u8(r, g, b))
        }
        8 => {
            let r = parse_pair(&hex[0..2])?;
            let g = parse_pair(&hex[2..4])?;
            let b = parse_pair(&hex[4..6])?;
            let a = parse_pair(&hex[6..8])?;
            Some(Color::srgba_u8(r, g, b, a))
        }
        _ => None,
    }
}

/// Resolves the studio felt, spotlight, and key-light colors from the selected game's
/// design language palette, with active Visual Pack theme overrides on top.
pub fn resolve_studio_theme_for_game(
    game_id: Option<&str>,
    active_pack: Option<&VisualPackSummary>,
) -> ResolvedStudioTheme {
    let base = crate::themes::GameStudioTheme::for_game(game_id);
    let default_felt = parse_hex_color(base.felt_hex).unwrap_or(DEFAULT_TABLE_FELT_COLOR);
    let default_key = parse_hex_color(base.key_light_hex).unwrap_or(DEFAULT_KEY_LIGHT_COLOR);
    let default_spot = parse_hex_color(base.turn_ring_hex).unwrap_or(DEFAULT_SPOTLIGHT_COLOR);

    let Some(theme) = active_pack.and_then(|p| p.theme.as_ref()) else {
        return ResolvedStudioTheme {
            table_felt: default_felt,
            spotlight_tint: default_spot,
            key_light_tint: default_key,
        };
    };
    let table_felt = theme
        .table_felt
        .as_deref()
        .and_then(parse_hex_color)
        .unwrap_or(default_felt);
    let spotlight_color = theme.spotlight_tint.as_deref().and_then(parse_hex_color);
    let spotlight_tint = spotlight_color.unwrap_or(default_spot);
    let key_light_tint = spotlight_color
        .map(|spot| blend_colors(default_key, spot, 0.35))
        .unwrap_or(default_key);

    ResolvedStudioTheme {
        table_felt,
        spotlight_tint,
        key_light_tint,
    }
}

/// Resolves the studio felt, spotlight, and key-light colors from the active Visual Pack theme.
/// Falls back cleanly to defaults when no pack is active or fields are omitted/invalid.
pub fn resolve_studio_theme(active_pack: Option<&VisualPackSummary>) -> ResolvedStudioTheme {
    let Some(theme) = active_pack.and_then(|p| p.theme.as_ref()) else {
        return ResolvedStudioTheme::default();
    };
    let table_felt = theme
        .table_felt
        .as_deref()
        .and_then(parse_hex_color)
        .unwrap_or(DEFAULT_TABLE_FELT_COLOR);
    let spotlight_color = theme.spotlight_tint.as_deref().and_then(parse_hex_color);
    let spotlight_tint = spotlight_color.unwrap_or(DEFAULT_SPOTLIGHT_COLOR);
    let key_light_tint = spotlight_color
        .map(|spot| blend_colors(DEFAULT_KEY_LIGHT_COLOR, spot, 0.35))
        .unwrap_or(DEFAULT_KEY_LIGHT_COLOR);

    ResolvedStudioTheme {
        table_felt,
        spotlight_tint,
        key_light_tint,
    }
}

fn blend_colors(a: Color, b: Color, t: f32) -> Color {
    let a = a.to_srgba();
    let b = b.to_srgba();
    let t = t.clamp(0.0, 1.0);
    Color::srgba(
        a.red + (b.red - a.red) * t,
        a.green + (b.green - a.green) * t,
        a.blue + (b.blue - a.blue) * t,
        a.alpha + (b.alpha - a.alpha) * t,
    )
}

/// Spawns the elliptical PlayLink game-show studio stage, lighting rig, camera, and shared assets.
pub fn setup_studio_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    graphics: Res<GraphicsSettings>,
) {
    commands.insert_resource(ClearColor(Color::srgb(0.020, 0.020, 0.048)));
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.42, 0.48, 0.72),
        brightness: 72.0,
        affects_lightmapped_meshes: true,
    });

    // Build shared reusable meshes and procedural fallback textures.
    let pedestal_mesh = make_mesh(&mut meshes, Cylinder::new(0.44, 0.36));
    let pedestal_ring_mesh = make_mesh(&mut meshes, Torus::new(0.39, 0.45));
    let body_mesh = make_mesh(&mut meshes, Capsule3d::new(0.21, 0.46));
    let head_mesh = make_mesh(&mut meshes, Sphere::new(0.20));
    let bot_visor_mesh = make_mesh(&mut meshes, Cuboid::new(0.26, 0.09, 0.14));
    let halo_mesh = make_mesh(&mut meshes, Torus::new(0.28, 0.34));
    let beacon_mesh = make_mesh(&mut meshes, Sphere::new(0.11));
    let card_slab_mesh = make_mesh(
        &mut meshes,
        Cuboid::new(CARD_WIDTH, CARD_HEIGHT, CARD_LENGTH),
    );
    let card_cap_mesh = make_mesh(
        &mut meshes,
        Plane3d::new(Vec3::Y, Vec2::new(CARD_WIDTH * 0.47, CARD_LENGTH * 0.47)),
    );

    let card_edge_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.94, 0.98),
        perceptual_roughness: 0.42,
        metallic: 0.05,
        ..default()
    });
    let card_back_image = images.add(crate::textures::build_highres_card_back_image("#2d3561"));
    let card_back_mat = materials.add(StandardMaterial {
        base_color_texture: Some(card_back_image),
        perceptual_roughness: 0.28,
        metallic: 0.14,
        ..default()
    });
    let unknown_img = images.add(crate::textures::build_highres_card_face_image(
        "unknown", "?", None, "#7884a5",
    ));
    let card_unknown_face_mat = materials.add(StandardMaterial {
        base_color_texture: Some(unknown_img),
        perceptual_roughness: 0.30,
        metallic: 0.06,
        ..default()
    });

    let felt_tex = images.add(crate::textures::build_felt_table_texture());
    let table_felt_mat = materials.add(StandardMaterial {
        base_color: DEFAULT_TABLE_FELT_COLOR,
        base_color_texture: Some(felt_tex),
        metallic: 0.04,
        perceptual_roughness: 0.86,
        ..default()
    });
    let wood_tex = images.add(crate::textures::build_wood_rail_texture());
    let wood_rail_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(wood_tex),
        metallic: 0.12,
        perceptual_roughness: 0.36,
        ..default()
    });
    let floor_tex = images.add(crate::textures::build_studio_floor_texture());
    let brass_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.84, 0.66, 0.30),
        metallic: 0.62,
        perceptual_roughness: 0.34,
        ..default()
    });
    let dark_chrome_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.11, 0.18),
        metallic: 0.82,
        perceptual_roughness: 0.28,
        ..default()
    });
    let bot_visor_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.75, 0.95, 1.0),
        emissive: LinearRgba::new(0.2, 2.2, 3.0, 1.0),
        metallic: 0.6,
        perceptual_roughness: 0.2,
        ..default()
    });
    let halo_active_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.88, 0.35),
        emissive: LinearRgba::new(3.8, 2.8, 0.5, 1.0),
        perceptual_roughness: 0.2,
        ..default()
    });
    let halo_idle_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.35, 0.45, 0.65, 0.3),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.5,
        ..default()
    });
    let beacon_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.28, 0.35),
        emissive: LinearRgba::new(4.2, 0.45, 0.55, 1.0),
        perceptual_roughness: 0.2,
        ..default()
    });

    let center_well_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.075, 0.14, 0.26),
        metallic: 0.2,
        perceptual_roughness: 0.42,
        ..default()
    });
    let cyan_neon_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.0, 0.90, 1.0),
        emissive: LinearRgba::new(0.0, 2.8, 4.0, 1.0),
        perceptual_roughness: 0.15,
        ..default()
    });
    let magenta_neon_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.22, 0.65),
        emissive: LinearRgba::new(4.0, 0.35, 2.2, 1.0),
        perceptual_roughness: 0.15,
        ..default()
    });
    commands.insert_resource(StudioAssets {
        pedestal_mesh,
        pedestal_ring_mesh,
        body_mesh,
        head_mesh,
        bot_visor_mesh,
        halo_mesh,
        beacon_mesh,
        card_slab_mesh,
        card_cap_mesh,
        card_edge_mat,
        card_back_mat,
        card_unknown_face_mat,
        table_felt_mat: table_felt_mat.clone(),
        center_well_mat: center_well_mat.clone(),
        neon_primary_mat: cyan_neon_mat.clone(),
        neon_secondary_mat: magenta_neon_mat.clone(),
        dark_chrome_mat: dark_chrome_mat.clone(),
        bot_visor_mat,
        halo_active_mat,
        halo_idle_mat,
        beacon_mat,
    });

    // --- Elliptical multi-tiered PlayLink studio stage (sized comfortably for 1-8 seats) ---
    let outer_floor_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(floor_tex),
        metallic: 0.20,
        perceptual_roughness: 0.58,
        ..default()
    });
    let dais_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.06, 0.065, 0.14),
        metallic: 0.45,
        perceptual_roughness: 0.38,
        ..default()
    });
    let pillar_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.06, 0.065, 0.13),
        metallic: 0.68,
        perceptual_roughness: 0.36,
        ..default()
    });

    // Outer moody floor disc
    spawn_static_mesh(
        &mut commands,
        make_built_mesh(
            &mut meshes,
            Cylinder::new(15.5, 0.16).mesh().resolution(64).build(),
        ),
        outer_floor_mat,
        Transform::from_xyz(0.0, -0.24, 0.0),
    );
    // Elevated elliptical studio dais + sleek cyan rim
    let unit_cyl_dais = make_built_mesh(
        &mut meshes,
        Cylinder::new(1.0, 0.18).mesh().resolution(96).build(),
    );
    spawn_static_mesh(
        &mut commands,
        unit_cyl_dais.clone(),
        cyan_neon_mat.clone(),
        Transform::from_xyz(0.0, -0.10, 0.0).with_scale(Vec3::new(7.90, 1.0, 6.45)),
    );
    spawn_static_mesh(
        &mut commands,
        unit_cyl_dais,
        dais_mat,
        Transform::from_xyz(0.0, -0.09, 0.0).with_scale(Vec3::new(7.78, 1.0, 6.33)),
    );
    // Elliptical table pedestal base
    spawn_static_mesh(
        &mut commands,
        make_built_mesh(
            &mut meshes,
            Cylinder::new(1.0, TABLE_SURFACE_Y - 0.1)
                .mesh()
                .resolution(64)
                .build(),
        ),
        dark_chrome_mat.clone(),
        Transform::from_xyz(0.0, (TABLE_SURFACE_Y - 0.1) * 0.5, 0.0)
            .with_scale(Vec3::new(2.35, 1.0, 1.65)),
    );
    // Outer warm walnut wood rail (96 smooth segments — Catan / luxury tabletop craft).
    // Positioned below TABLE_SURFACE_Y so the recessed felt, brass trim, trays, and cards sit on top.
    spawn_static_mesh(
        &mut commands,
        make_built_mesh(
            &mut meshes,
            Cylinder::new(1.0, 0.22).mesh().resolution(96).build(),
        ),
        wood_rail_mat.clone(),
        Transform::from_xyz(0.0, TABLE_SURFACE_Y - 0.12, 0.0).with_scale(Vec3::new(
            TABLE_RADIUS_X + 0.34,
            1.0,
            TABLE_RADIUS_Z + 0.34,
        )),
    );
    // Inset brass / theme accent ring collar flush between rail and felt.
    spawn_static_mesh(
        &mut commands,
        make_built_mesh(
            &mut meshes,
            Cylinder::new(1.0, 0.16).mesh().resolution(96).build(),
        ),
        brass_mat.clone(),
        Transform::from_xyz(0.0, TABLE_SURFACE_Y - 0.084, 0.0).with_scale(Vec3::new(
            TABLE_RADIUS_X + 0.07,
            1.0,
            TABLE_RADIUS_Z + 0.07,
        )),
    );
    // Smooth 96-segment woven baize felt table top.
    let felt_entity = spawn_static_mesh(
        &mut commands,
        make_built_mesh(
            &mut meshes,
            Cylinder::new(1.0, 0.14).mesh().resolution(96).build(),
        ),
        table_felt_mat,
        Transform::from_xyz(0.0, TABLE_SURFACE_Y - 0.07, 0.0).with_scale(Vec3::new(
            TABLE_RADIUS_X,
            1.0,
            TABLE_RADIUS_Z,
        )),
    );
    commands.entity(felt_entity).insert(TableFeltMarker);

    // Elliptical recessed center well with brass lip + wood deck/discard trays.
    let unit_well = make_built_mesh(
        &mut meshes,
        Cylinder::new(1.0, 0.015).mesh().resolution(64).build(),
    );
    spawn_static_mesh(
        &mut commands,
        unit_well.clone(),
        brass_mat.clone(),
        Transform::from_xyz(0.0, TABLE_SURFACE_Y + 0.002, 0.0)
            .with_scale(Vec3::new(2.08, 1.0, 1.40)),
    );
    spawn_static_mesh(
        &mut commands,
        unit_well,
        center_well_mat,
        Transform::from_xyz(0.0, TABLE_SURFACE_Y + 0.005, 0.0)
            .with_scale(Vec3::new(2.01, 1.0, 1.34)),
    );
    // Physical walnut card trays for Deck (-X) and Discard (+X).
    let tray_mesh = make_mesh(
        &mut meshes,
        Cuboid::new(CARD_WIDTH + 0.16, 0.036, CARD_LENGTH + 0.16),
    );
    for tx in [-0.52_f32, 0.52_f32] {
        spawn_static_mesh(
            &mut commands,
            tray_mesh.clone(),
            wood_rail_mat.clone(),
            Transform::from_xyz(tx, TABLE_SURFACE_Y + 0.012, 0.0),
        );
    }

    // 6 sleek flat glowing Turn Direction Chevrons hugging the center well rim (shown only when game reverses).
    let chevron_mesh = make_mesh(&mut meshes, Cone::new(0.085, 0.24));
    for i in 0..6 {
        let entity = spawn_static_mesh(
            &mut commands,
            chevron_mesh.clone(),
            cyan_neon_mat.clone(),
            Transform::from_xyz(0.0, TABLE_SURFACE_Y + 0.024, 0.0)
                .with_scale(Vec3::new(1.0, 1.0, 0.28)),
        );
        commands
            .entity(entity)
            .insert((TurnChevronMarker { index: i }, bevy::light::NotShadowCaster));
    }

    // Diegetic glowing aiming reticle ring driven by live phone/bot AimingTarget presence.
    let reticle_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.32, 0.56),
        emissive: LinearRgba::new(5.5, 0.85, 2.2, 1.0),
        unlit: true,
        ..default()
    });
    commands.spawn((
        Mesh3d(make_mesh(&mut meshes, Torus::new(0.56, 0.62))),
        MeshMaterial3d(reticle_mat),
        Transform::from_xyz(0.0, TABLE_SURFACE_Y + 0.03, 0.0),
        Visibility::Hidden,
        TargetReticleMarker,
        bevy::light::NotShadowCaster,
    ));

    // Physical sliding Dealer / Turn Puck gliding to the active seat each turn.
    let puck_entity = spawn_static_mesh(
        &mut commands,
        make_built_mesh(
            &mut meshes,
            Cylinder::new(0.24, 0.048).mesh().resolution(32).build(),
        ),
        brass_mat.clone(),
        Transform::from_xyz(0.0, TABLE_SURFACE_Y + 0.03, 0.0),
    );
    commands.entity(puck_entity).insert(TurnPuckMarker);
    commands.entity(puck_entity).with_children(|p| {
        spawn_child_mesh(
            p,
            make_mesh(&mut meshes, Torus::new(0.16, 0.22)),
            magenta_neon_mat.clone(),
            Transform::from_xyz(0.0, 0.028, 0.0),
            (),
        );
    });

    // Overhead Hanging Pendant Studio Lamp (Buckshot-Roulette atmospheric anchor).
    // Marked NotShadowCaster (and omitted from Solari RT BLAS) so it never casts a black oval onto the felt.
    let bulb_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.94, 0.78),
        emissive: LinearRgba::new(4.2, 3.3, 1.8, 1.0),
        ..default()
    });
    let lamp_root = commands
        .spawn((
            Transform::from_xyz(0.0, 6.2, 0.0),
            Visibility::default(),
            PendantLampMarker,
        ))
        .id();
    commands.entity(lamp_root).with_children(|l| {
        l.spawn((
            Mesh3d(make_mesh(&mut meshes, Cylinder::new(0.03, 4.0))),
            MeshMaterial3d(dark_chrome_mat.clone()),
            Transform::from_xyz(0.0, 2.0, 0.0),
            bevy::light::NotShadowCaster,
        ));
        l.spawn((
            Mesh3d(make_built_mesh(
                &mut meshes,
                Cone::new(1.05, 0.56).mesh().resolution(32).build(),
            )),
            MeshMaterial3d(dark_chrome_mat.clone()),
            Transform::from_xyz(0.0, -0.22, 0.0),
            bevy::light::NotShadowCaster,
        ));
        l.spawn((
            Mesh3d(make_mesh(&mut meshes, Torus::new(0.98, 1.06))),
            MeshMaterial3d(brass_mat),
            Transform::from_xyz(0.0, -0.49, 0.0),
            bevy::light::NotShadowCaster,
        ));
        l.spawn((
            Mesh3d(make_mesh(&mut meshes, Sphere::new(0.24))),
            MeshMaterial3d(bulb_mat),
            Transform::from_xyz(0.0, -0.42, 0.0),
            bevy::light::NotShadowCaster,
            PendantBulbMarker,
        ));
    });

    // Architectural studio perimeter pillars arranged around an outer ellipse.
    let pillar_mesh = make_mesh(&mut meshes, Cylinder::new(0.24, 6.4));
    let pillar_strip_mesh = make_mesh(&mut meshes, Cuboid::new(0.08, 4.8, 0.08));
    let cyan_strip_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.0, 0.9, 1.0),
        emissive: LinearRgba::new(0.0, 2.2, 3.4, 1.0),
        ..default()
    });
    for i in 0..8 {
        let angle = (i as f32 / 8.0) * TAU + PI / 8.0;
        let x = angle.sin() * 10.2;
        let z = angle.cos() * 8.6;
        spawn_static_mesh(
            &mut commands,
            pillar_mesh.clone(),
            pillar_mat.clone(),
            Transform::from_xyz(x, 3.0, z),
        );
        let strip_mat = if i % 2 == 0 {
            magenta_neon_mat.clone()
        } else {
            cyan_strip_mat.clone()
        };
        let inward_rot = Quat::from_rotation_y((-x).atan2(-z));
        spawn_static_mesh(
            &mut commands,
            pillar_strip_mesh.clone(),
            strip_mat,
            Transform::from_xyz(x * 0.96, 2.8, z * 0.96).with_rotation(inward_rot),
        );
    }

    // --- Broadcast Studio Lighting Rig (tuned for GTX 1650 chiaroscuro without shadow acne) ---
    let shadows_on = !matches!(
        graphics.active_tier,
        GraphicsTier::Low | GraphicsTier::SolariPathTracing
    );

    commands.spawn((
        DirectionalLight {
            color: DEFAULT_KEY_LIGHT_COLOR,
            illuminance: 4_600.0,
            shadow_maps_enabled: shadows_on,
            contact_shadows_enabled: false,
            shadow_depth_bias: 0.04,
            shadow_normal_bias: 1.8,
            ..default()
        },
        Transform::from_xyz(4.2, 9.8, 5.4)
            .looking_at(Vec3::new(0.0, TABLE_SURFACE_Y, -0.4), Vec3::Y),
        StudioKeyLight,
    ));

    // Electric cyan rim light
    commands.spawn((
        PointLight {
            color: Color::srgb(0.12, 0.88, 1.0),
            intensity: 950_000.0,
            range: 24.0,
            shadow_maps_enabled: false,
            contact_shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(-7.6, 4.4, -4.0),
        StudioRimLight {
            base_intensity: 950_000.0,
        },
    ));

    // Vibrant magenta rim light
    commands.spawn((
        PointLight {
            color: Color::srgb(1.0, 0.25, 0.68),
            intensity: 850_000.0,
            range: 24.0,
            shadow_maps_enabled: false,
            contact_shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(7.6, 4.2, -3.6),
        StudioRimLight {
            base_intensity: 850_000.0,
        },
    ));

    // Tight dramatic overhead pendant SpotLight tracking the active player's seat.
    commands.spawn((
        SpotLight {
            color: DEFAULT_SPOTLIGHT_COLOR,
            intensity: 3_800_000.0,
            range: 24.0,
            inner_angle: 0.22,
            outer_angle: 0.54,
            shadow_maps_enabled: shadows_on,
            contact_shadows_enabled: false,
            shadow_depth_bias: 0.04,
            shadow_normal_bias: 1.8,
            ..default()
        },
        Transform::from_xyz(0.0, 5.45, 0.0)
            .looking_at(Vec3::new(0.0, TABLE_SURFACE_Y, 0.0), Vec3::Z),
        ActiveSeatSpotlight {
            target_pos: Vec3::new(0.0, TABLE_SURFACE_Y, 0.0),
        },
    ));

    // Secondary Target / Duel SpotLight sweeping cleanly onto aimed opponents or duel partners.
    commands.spawn((
        SpotLight {
            color: Color::srgb(1.0, 0.35, 0.60),
            intensity: 0.0,
            range: 22.0,
            inner_angle: 0.16,
            outer_angle: 0.42,
            shadow_maps_enabled: false,
            contact_shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(0.0, 5.45, 0.0)
            .looking_at(Vec3::new(0.0, TABLE_SURFACE_Y, -1.0), Vec3::Z),
        TargetSpotlight,
    ));

    // --- Broadcast TV Camera (Smart Hero Framing driven by Adaptive Stage Director) ---
    let cam = commands
        .spawn((
            Camera3d::default(),
            Transform::from_xyz(1.5, 4.95, 11.2).looking_at(Vec3::new(1.25, 1.05, -0.55), Vec3::Y),
            StudioCamera,
        ))
        .id();

    apply_camera_tier(
        &mut commands,
        cam,
        graphics.active_tier,
        graphics.solari_available(),
    );
}

/// Applies live graphics tier changes (`F2`, Settings modal, or adapter probe result) to camera and lights.
pub fn sync_graphics_tier(
    mut commands: Commands,
    mut graphics: ResMut<GraphicsSettings>,
    settings: Option<Res<crate::settings::HostSettings>>,
    camera_q: Query<Entity, With<StudioCamera>>,
    mut key_light_q: Query<&mut DirectionalLight, With<StudioKeyLight>>,
    mut spot_q: Query<&mut SpotLight, With<ActiveSeatSpotlight>>,
    mut rim_q: Query<(&mut PointLight, &StudioRimLight)>,
) {
    let settings_changed = settings.as_ref().is_some_and(|s| s.is_changed());
    if !graphics.dirty && !settings_changed {
        return;
    }
    graphics.dirty = false;

    let tier = graphics.active_tier;
    let user_shadows = settings.as_ref().map(|s| s.shadows_enabled).unwrap_or(true);
    let shadows_on =
        user_shadows && !matches!(tier, GraphicsTier::Low | GraphicsTier::SolariPathTracing);

    for entity in &camera_q {
        apply_camera_tier(&mut commands, entity, tier, graphics.solari_available());
    }
    for mut key in &mut key_light_q {
        key.shadow_maps_enabled = shadows_on;
        key.contact_shadows_enabled = false;
    }
    for mut spot in &mut spot_q {
        spot.shadow_maps_enabled = shadows_on;
        spot.contact_shadows_enabled = false;
    }
    let rim_scale = match tier {
        GraphicsTier::Low => 0.55,
        GraphicsTier::Medium => 0.85,
        GraphicsTier::High | GraphicsTier::SolariPathTracing => 1.0,
    };
    for (mut light, rim) in &mut rim_q {
        light.intensity = rim.base_intensity * rim_scale;
    }
}

/// Applies live Visual Pack theme colors (`table_felt`, `spotlight_tint`) onto the felt table
/// material and studio lighting rig, resetting cleanly to defaults when no pack is active.
#[allow(clippy::too_many_arguments)]
pub fn sync_studio_theme(
    tv_state: Res<LatestTvState>,
    mut theme_state: ResMut<StudioThemeState>,
    studio_assets: Option<Res<StudioAssets>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    felt_q: Query<&MeshMaterial3d<StandardMaterial>, With<TableFeltMarker>>,
    mut key_light_q: Query<&mut DirectionalLight, With<StudioKeyLight>>,
    mut spot_q: Query<&mut SpotLight, With<ActiveSeatSpotlight>>,
) {
    if theme_state.last_rev == tv_state.revision && tv_state.revision != 0 {
        return;
    }
    theme_state.last_rev = tv_state.revision;

    let active_pack = tv_state.active_pack();
    let game_id = tv_state.selected_game_id();
    let game_theme = crate::themes::GameStudioTheme::for_game(game_id);
    let resolved = resolve_studio_theme_for_game(game_id, active_pack);
    let pack_id = active_pack.map(|p| p.id.clone());

    if resolved == theme_state.resolved && pack_id == theme_state.active_pack_id {
        return;
    }
    theme_state.resolved = resolved;
    theme_state.active_pack_id = pack_id;

    if let Some(mats) = materials.as_deref_mut() {
        if let Some(assets) = studio_assets.as_deref() {
            if let Some(mut mat) = mats.get_mut(&assets.table_felt_mat) {
                mat.base_color = resolved.table_felt;
            }
            if let Some(mut mat) = mats.get_mut(&assets.center_well_mat)
                && let Some(c) = parse_hex_color(game_theme.center_well_hex)
            {
                mat.base_color = c;
            }
            if let Some(mut mat) = mats.get_mut(&assets.neon_primary_mat)
                && let Some(c) = parse_hex_color(game_theme.neon_primary_hex)
            {
                mat.base_color = c;
                let lin = c.to_linear();
                mat.emissive = LinearRgba::new(lin.red * 3.0, lin.green * 3.0, lin.blue * 3.0, 1.0);
            }
            if let Some(mut mat) = mats.get_mut(&assets.neon_secondary_mat)
                && let Some(c) = parse_hex_color(game_theme.neon_secondary_hex)
            {
                mat.base_color = c;
                let lin = c.to_linear();
                mat.emissive = LinearRgba::new(lin.red * 3.0, lin.green * 3.0, lin.blue * 3.0, 1.0);
            }
        }
        for mat_handle in &felt_q {
            if let Some(mut mat) = mats.get_mut(&mat_handle.0) {
                mat.base_color = resolved.table_felt;
            }
        }
    }
    for mut key in &mut key_light_q {
        key.color = resolved.key_light_tint;
    }
    for mut spot in &mut spot_q {
        spot.color = resolved.spotlight_tint;
    }
}

/// Optional rendering/asset resources bundled so [`sync_table_entities`] stays within Bevy's
/// system parameter limit while working cleanly in headless `MinimalPlugins` mode.
#[derive(bevy::ecs::system::SystemParam)]
pub struct TableCardAssets<'w> {
    pub bridge: Option<Res<'w, ServerBridge>>,
    pub studio_assets: Option<Res<'w, StudioAssets>>,
    pub meshes: Option<ResMut<'w, Assets<Mesh>>>,
    pub materials: Option<ResMut<'w, Assets<StandardMaterial>>>,
    pub images: Option<ResMut<'w, Assets<Image>>>,
    pub card_cache: Option<ResMut<'w, CardMaterialCache>>,
}

/// Synchronizes logical [`SeatAvatarEntity`] and [`TableCardEntity`] ECS entities from
/// [`LatestTvState::table_scene`]. Works cleanly with or without 3D rendering resources.
#[allow(clippy::too_many_arguments)]
pub fn sync_table_entities(
    mut commands: Commands,
    tv_state: Res<LatestTvState>,
    mut assets_res: TableCardAssets,
    mut last_rev: Local<u64>,
    mut seats_q: Query<(Entity, &mut SeatAvatarEntity, Option<&Children>)>,
    mut cards_q: Query<(Entity, &mut TableCardEntity, Option<&Children>)>,
    body_marker_q: Query<&MeshMaterial3d<StandardMaterial>, With<AvatarBodyMarker>>,
    ring_marker_q: Query<&MeshMaterial3d<StandardMaterial>, With<AvatarPedestalRingMarker>>,
    halo_q: Query<Entity, With<AvatarHaloMarker>>,
    beacon_q: Query<Entity, With<AvatarBeaconMarker>>,
    face_cap_q: Query<Entity, With<CardFaceCapMarker>>,
    back_cap_q: Query<Entity, With<CardBackCapMarker>>,
    mut spotlight_q: Query<&mut ActiveSeatSpotlight>,
) {
    if *last_rev == tv_state.revision {
        return;
    }
    *last_rev = tv_state.revision;

    let Some(snapshot) = tv_state.snapshot.as_ref() else {
        for (entity, _, _) in &seats_q {
            commands.entity(entity).despawn();
        }
        for (entity, _, _) in &cards_q {
            commands.entity(entity).despawn();
        }
        return;
    };

    let active_pack = tv_state.active_pack();
    let pack_changed = assets_res.card_cache.as_mut().is_some_and(|cache| {
        cache.sync_active_pack(
            active_pack.map(|p| p.id.as_str()),
            active_pack.map(|p| p.revision).unwrap_or(0),
        )
    });

    let scene = snapshot.table_scene.as_ref();
    let desired_seats = build_desired_seats(snapshot, scene);
    let desired_cards = build_desired_cards(scene);
    let deck_back_key = scene
        .map(|s| s.deck_back_key.as_str())
        .filter(|k| !k.is_empty())
        .unwrap_or("back");

    // Index existing seat entities by PlayerId.
    let mut existing_seats: HashMap<PlayerId, Entity> = HashMap::new();
    let mut seen_seats: HashSet<PlayerId> = HashSet::new();
    for (entity, seat, _) in &seats_q {
        existing_seats.insert(seat.player_id.clone(), entity);
    }

    let mut active_seat_pos = Vec3::new(0.0, TABLE_SURFACE_Y, 0.0);

    for desired in &desired_seats {
        seen_seats.insert(desired.player_id.clone());
        if desired.is_active {
            active_seat_pos = desired.anchor_pos;
        }

        if let Some(&entity) = existing_seats.get(&desired.player_id) {
            if let Ok((_, mut seat, children)) = seats_q.get_mut(entity) {
                let profile_changed = seat.avatar_profile != desired.avatar_profile
                    || seat.is_bot != desired.is_bot
                    || seat.connected != desired.connected;
                let avatar_changed =
                    seat.avatar_id != desired.avatar_id || seat.connected != desired.connected;
                *seat = desired.clone();

                if profile_changed {
                    if let (Some(assets), Some(meshes_res), Some(mats), Some(imgs)) = (
                        assets_res.studio_assets.as_deref(),
                        assets_res.meshes.as_deref_mut(),
                        assets_res.materials.as_deref_mut(),
                        assets_res.images.as_deref_mut(),
                    ) {
                        commands.entity(entity).despawn_children();
                        crate::avatars::attach_custom_seat_visuals(
                            &mut commands,
                            entity,
                            desired,
                            assets,
                            meshes_res,
                            mats,
                            imgs,
                            assets_res.bridge.as_deref(),
                        );
                    }
                } else if let (Some(assets), Some(mats), Some(children)) = (
                    assets_res.studio_assets.as_deref(),
                    assets_res.materials.as_deref_mut(),
                    children,
                ) {
                    update_seat_visuals(
                        &mut commands,
                        children,
                        desired,
                        avatar_changed,
                        assets,
                        mats,
                        &body_marker_q,
                        &ring_marker_q,
                        &halo_q,
                        &beacon_q,
                    );
                }
            }
        } else {
            let tf = Transform::from_translation(desired.anchor_pos)
                .with_rotation(Quat::from_rotation_y(desired.yaw));
            let entity = commands
                .spawn((desired.clone(), tf, Visibility::default()))
                .id();

            if let (Some(assets), Some(meshes_res), Some(mats), Some(imgs)) = (
                assets_res.studio_assets.as_deref(),
                assets_res.meshes.as_deref_mut(),
                assets_res.materials.as_deref_mut(),
                assets_res.images.as_deref_mut(),
            ) {
                crate::avatars::attach_custom_seat_visuals(
                    &mut commands,
                    entity,
                    desired,
                    assets,
                    meshes_res,
                    mats,
                    imgs,
                    assets_res.bridge.as_deref(),
                );
            }
        }
    }

    for (entity, seat, _) in &seats_q {
        if !seen_seats.contains(&seat.player_id) {
            commands.entity(entity).despawn();
        }
    }

    // Update dynamic overhead spotlight target.
    for mut spot in &mut spotlight_q {
        spot.target_pos = active_seat_pos;
    }

    // Index existing card entities by CardZone.
    let mut existing_cards: HashMap<CardZone, Entity> = HashMap::new();
    let mut seen_cards: HashSet<CardZone> = HashSet::new();
    for (entity, card, _) in &cards_q {
        existing_cards.insert(card.zone, entity);
    }

    for desired in &desired_cards {
        seen_cards.insert(desired.zone);
        if let Some(&entity) = existing_cards.get(&desired.zone) {
            if let Ok((_, mut card, children)) = cards_q.get_mut(entity) {
                let visual_changed = pack_changed
                    || card.card_key != desired.card_key
                    || card.face_up != desired.face_up
                    || card.label != desired.label
                    || card.accent_hex != desired.accent_hex;
                *card = desired.clone();

                if visual_changed
                    && let (Some(assets), Some(mats), Some(imgs), Some(cache), Some(children)) = (
                        assets_res.studio_assets.as_deref(),
                        assets_res.materials.as_deref_mut(),
                        assets_res.images.as_deref_mut(),
                        assets_res.card_cache.as_deref_mut(),
                        children,
                    )
                {
                    let (face_mat, back_mat) = resolve_card_cap_materials(
                        desired,
                        deck_back_key,
                        active_pack,
                        assets_res.bridge.as_deref(),
                        assets,
                        imgs,
                        mats,
                        cache,
                    );
                    for child in children.iter() {
                        if face_cap_q.contains(child) {
                            commands
                                .entity(child)
                                .insert(MeshMaterial3d(face_mat.clone()));
                        } else if back_cap_q.contains(child) {
                            commands
                                .entity(child)
                                .insert(MeshMaterial3d(back_mat.clone()));
                        }
                    }
                }
            }
        } else {
            let start_pos = if matches!(desired.zone, CardZone::DrawDeck | CardZone::DiscardPile) {
                desired.target_pos
            } else {
                Vec3::new(-0.52, TABLE_SURFACE_Y + 0.35, 0.0)
            };
            let tf = Transform::from_translation(start_pos)
                .with_rotation(desired.target_rot)
                .with_scale(desired.target_scale);
            let entity = commands
                .spawn((desired.clone(), tf, Visibility::default()))
                .id();

            if let (Some(assets), Some(mats), Some(imgs), Some(cache)) = (
                assets_res.studio_assets.as_deref(),
                assets_res.materials.as_deref_mut(),
                assets_res.images.as_deref_mut(),
                assets_res.card_cache.as_deref_mut(),
            ) {
                let (face_mat, back_mat) = resolve_card_cap_materials(
                    desired,
                    deck_back_key,
                    active_pack,
                    assets_res.bridge.as_deref(),
                    assets,
                    imgs,
                    mats,
                    cache,
                );
                attach_card_visuals(
                    &mut commands,
                    entity,
                    desired.zone,
                    assets,
                    face_mat,
                    back_mat,
                );
            }
        }
    }

    for (entity, card, _) in &cards_q {
        if !seen_cards.contains(&card.zone) {
            commands.entity(entity).despawn();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_card_cap_materials(
    card: &TableCardEntity,
    deck_back_key: &str,
    active_pack: Option<&VisualPackSummary>,
    bridge: Option<&ServerBridge>,
    assets: &StudioAssets,
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
    cache: &mut CardMaterialCache,
) -> (Handle<StandardMaterial>, Handle<StandardMaterial>) {
    let loader =
        |pack_id: &str, rel_path: &str| bridge.and_then(|b| b.read_pack_asset(pack_id, rel_path));

    let face_mat = if card.face_up {
        cache
            .get_or_insert_material_ex(
                active_pack,
                &card.card_key,
                true,
                &card.label,
                card.sublabel.as_deref(),
                &card.accent_hex,
                card.secondary_accent_hex.as_deref(),
                images,
                materials,
                loader,
            )
            .0
    } else {
        assets.card_unknown_face_mat.clone()
    };

    let back_key = if !card.face_up && !card.card_key.is_empty() {
        card.card_key.as_str()
    } else {
        deck_back_key
    };
    let back_mat = if active_pack.is_some() || !card.face_up {
        cache
            .get_or_insert_material(
                active_pack,
                back_key,
                false,
                "",
                None,
                &card.accent_hex,
                images,
                materials,
                loader,
            )
            .0
    } else {
        assets.card_back_mat.clone()
    };

    (face_mat, back_mat)
}

type CardFilter = (
    Without<SeatAvatarEntity>,
    Without<DeckStackBodyMarker>,
    Without<ActiveSeatSpotlight>,
    Without<TargetSpotlight>,
    Without<TargetReticleMarker>,
    Without<TurnChevronMarker>,
    Without<TurnPuckMarker>,
    Without<PendantLampMarker>,
    Without<crate::avatars::AvatarHandMarker>,
    Without<crate::avatars::AvatarHeadMarker>,
    Without<crate::choreography::FlyingCardAnim>,
    Without<crate::choreography::SlotPulseRing>,
);
type DeckBodyFilter = (
    With<DeckStackBodyMarker>,
    Without<TableCardEntity>,
    Without<SeatAvatarEntity>,
    Without<ActiveSeatSpotlight>,
    Without<TargetSpotlight>,
    Without<TargetReticleMarker>,
    Without<TurnChevronMarker>,
    Without<TurnPuckMarker>,
    Without<PendantLampMarker>,
    Without<crate::avatars::AvatarHandMarker>,
    Without<crate::avatars::AvatarHeadMarker>,
    Without<crate::choreography::FlyingCardAnim>,
    Without<crate::choreography::SlotPulseRing>,
);
type SeatFilter = (
    Without<TableCardEntity>,
    Without<DeckStackBodyMarker>,
    Without<ActiveSeatSpotlight>,
    Without<TargetSpotlight>,
    Without<TargetReticleMarker>,
    Without<TurnChevronMarker>,
    Without<TurnPuckMarker>,
    Without<PendantLampMarker>,
    Without<crate::avatars::AvatarHandMarker>,
    Without<crate::avatars::AvatarHeadMarker>,
    Without<crate::choreography::FlyingCardAnim>,
    Without<crate::choreography::SlotPulseRing>,
);
type HandFilter = (
    With<crate::avatars::AvatarHandMarker>,
    Without<SeatAvatarEntity>,
    Without<TableCardEntity>,
    Without<DeckStackBodyMarker>,
    Without<ActiveSeatSpotlight>,
    Without<TargetSpotlight>,
    Without<TargetReticleMarker>,
    Without<TurnChevronMarker>,
    Without<TurnPuckMarker>,
    Without<PendantLampMarker>,
    Without<crate::avatars::AvatarHeadMarker>,
    Without<crate::choreography::FlyingCardAnim>,
    Without<crate::choreography::SlotPulseRing>,
);
type HeadFilter = (
    With<crate::avatars::AvatarHeadMarker>,
    Without<crate::avatars::AvatarHandMarker>,
    Without<SeatAvatarEntity>,
    Without<TableCardEntity>,
    Without<DeckStackBodyMarker>,
    Without<ActiveSeatSpotlight>,
    Without<TargetSpotlight>,
    Without<TargetReticleMarker>,
    Without<TurnChevronMarker>,
    Without<TurnPuckMarker>,
    Without<PendantLampMarker>,
    Without<crate::choreography::FlyingCardAnim>,
    Without<crate::choreography::SlotPulseRing>,
);
type SpotlightFilter = (
    Without<TargetSpotlight>,
    Without<TargetReticleMarker>,
    Without<SeatAvatarEntity>,
    Without<TableCardEntity>,
    Without<DeckStackBodyMarker>,
    Without<TurnChevronMarker>,
    Without<TurnPuckMarker>,
    Without<PendantLampMarker>,
    Without<crate::avatars::AvatarHandMarker>,
    Without<crate::avatars::AvatarHeadMarker>,
    Without<crate::choreography::FlyingCardAnim>,
    Without<crate::choreography::SlotPulseRing>,
);
type TargetSpotFilter = (
    With<TargetSpotlight>,
    Without<ActiveSeatSpotlight>,
    Without<TargetReticleMarker>,
    Without<SeatAvatarEntity>,
    Without<TableCardEntity>,
    Without<DeckStackBodyMarker>,
    Without<TurnChevronMarker>,
    Without<TurnPuckMarker>,
    Without<PendantLampMarker>,
    Without<crate::avatars::AvatarHandMarker>,
    Without<crate::avatars::AvatarHeadMarker>,
    Without<crate::choreography::FlyingCardAnim>,
    Without<crate::choreography::SlotPulseRing>,
);
type ReticleFilter = (
    With<TargetReticleMarker>,
    Without<TargetSpotlight>,
    Without<ActiveSeatSpotlight>,
    Without<SeatAvatarEntity>,
    Without<TableCardEntity>,
    Without<DeckStackBodyMarker>,
    Without<TurnChevronMarker>,
    Without<TurnPuckMarker>,
    Without<PendantLampMarker>,
    Without<crate::avatars::AvatarHandMarker>,
    Without<crate::avatars::AvatarHeadMarker>,
    Without<crate::choreography::FlyingCardAnim>,
    Without<crate::choreography::SlotPulseRing>,
);
type ChevronFilter = (
    With<TurnChevronMarker>,
    Without<SeatAvatarEntity>,
    Without<TableCardEntity>,
    Without<DeckStackBodyMarker>,
    Without<ActiveSeatSpotlight>,
    Without<TargetSpotlight>,
    Without<TargetReticleMarker>,
    Without<TurnPuckMarker>,
    Without<PendantLampMarker>,
    Without<crate::avatars::AvatarHandMarker>,
    Without<crate::avatars::AvatarHeadMarker>,
    Without<crate::choreography::FlyingCardAnim>,
    Without<crate::choreography::SlotPulseRing>,
);
type PuckFilter = (
    With<TurnPuckMarker>,
    Without<SeatAvatarEntity>,
    Without<TableCardEntity>,
    Without<DeckStackBodyMarker>,
    Without<ActiveSeatSpotlight>,
    Without<TargetSpotlight>,
    Without<TargetReticleMarker>,
    Without<TurnChevronMarker>,
    Without<PendantLampMarker>,
    Without<crate::avatars::AvatarHandMarker>,
    Without<crate::avatars::AvatarHeadMarker>,
    Without<crate::choreography::FlyingCardAnim>,
    Without<crate::choreography::SlotPulseRing>,
);
type LampFilter = (
    With<PendantLampMarker>,
    Without<SeatAvatarEntity>,
    Without<TableCardEntity>,
    Without<DeckStackBodyMarker>,
    Without<ActiveSeatSpotlight>,
    Without<TargetSpotlight>,
    Without<TargetReticleMarker>,
    Without<TurnChevronMarker>,
    Without<TurnPuckMarker>,
    Without<crate::avatars::AvatarHandMarker>,
    Without<crate::avatars::AvatarHeadMarker>,
    Without<crate::choreography::FlyingCardAnim>,
    Without<crate::choreography::SlotPulseRing>,
);

/// Extra optional resources for [`animate_studio_entities`] to stay within Bevy's parameter cap.
#[derive(bevy::ecs::system::SystemParam)]
pub struct AnimateExtras<'w> {
    pub presence: Option<Res<'w, crate::bridge::LatestPresenceState>>,
    pub ambient: Option<ResMut<'w, GlobalAmbientLight>>,
    pub settings: Option<Res<'w, crate::settings::HostSettings>>,
    pub theme_state: Option<Res<'w, StudioThemeState>>,
    pub tv_state: Option<Res<'w, LatestTvState>>,
    pub choreo: Option<Res<'w, crate::choreography::ChoreographyState>>,
}

/// Smoothly animates cards (slide, flip, Buckshot inspection lift, live diegetic presence lifts),
/// deck thickness beneath the top card back, avatar gaze/hands/twirls, dynamic tension chiaroscuro
/// lighting, secondary target spotlight & aiming reticle, sleek direction ring, and dealer puck.
#[allow(clippy::too_many_arguments)]
pub fn animate_studio_entities(
    time: Res<Time>,
    mut extras: AnimateExtras,
    mut cards_q: Query<
        (
            &TableCardEntity,
            &mut Transform,
            &mut Visibility,
            Option<&Children>,
        ),
        CardFilter,
    >,
    mut deck_body_q: Query<&mut Transform, DeckBodyFilter>,
    mut seats_q: Query<(&SeatAvatarEntity, &mut Transform, Option<&Children>), SeatFilter>,
    mut hand_q: Query<(&crate::avatars::AvatarHandMarker, &mut Transform), HandFilter>,
    mut head_q: Query<(&crate::avatars::AvatarHeadMarker, &mut Transform), HeadFilter>,
    mut spotlight_q: Query<(&ActiveSeatSpotlight, &mut Transform, &mut SpotLight), SpotlightFilter>,
    mut target_spot_q: Query<(&mut Transform, &mut SpotLight), TargetSpotFilter>,
    mut reticle_q: Query<(&mut Transform, &mut Visibility), ReticleFilter>,
    mut chevron_q: Query<(&TurnChevronMarker, &mut Transform, &mut Visibility), ChevronFilter>,
    mut puck_q: Query<(&mut Transform, &mut Visibility), PuckFilter>,
    mut lamp_q: Query<&mut Transform, LampFilter>,
) {
    let dt = time.delta_secs().min(0.05);
    let reduced = extras.settings.as_ref().is_some_and(|s| s.reduced_motion);
    let lerp_t = if reduced {
        1.0
    } else {
        1.0 - (-10.0 * dt).exp()
    };
    let elapsed = time.elapsed_secs();
    let scene = extras.tv_state.as_ref().and_then(|s| s.table_scene());
    let tension = scene
        .map(|sc| (sc.tension_level as f32 / 100.0).clamp(0.0, 1.0))
        .unwrap_or(0.15);
    let is_hazard =
        scene.is_some_and(|sc| sc.stage_mode == platform_core::StageMode::HazardShowdown);

    for (card, mut tf, mut vis, children) in &mut cards_q {
        let hidden = extras
            .choreo
            .as_ref()
            .is_some_and(|c| c.hidden_destinations.contains_key(&card.zone));
        *vis = if hidden {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };

        let mut goal_pos = card.target_pos;
        let mut goal_rot = card.target_rot;
        let mut goal_scale = card.target_scale;

        // Live diegetic presence lift for focused/held/peeked slots (never reveals face-down cards!).
        if let (CardZone::PlayerSlot { slot_index, .. }, Some(owner), Some(pres)) =
            (card.zone, card.owner_id.as_ref(), extras.presence.as_ref())
        {
            let (p_lift, p_scale) =
                crate::director::presence_card_lift(pres.get(owner), slot_index, card.face_up);
            goal_pos += p_lift;
            goal_scale *= p_scale;
        }

        // Gentle breathing hover when a player is holding/inspecting a drawn card.
        if !reduced
            && matches!(card.zone, CardZone::CenterCard { .. })
            && card.owner_id.is_some()
            && goal_pos.y > TABLE_SURFACE_Y + 0.35
        {
            goal_pos.y += (elapsed * 3.0).sin() * 0.035;
        }

        // Buckshot-Roulette-style inspection lift or flip roll on targeted slots.
        if let Some(lift) = extras
            .choreo
            .as_ref()
            .and_then(|c| c.slot_lifts.get(&card.zone))
        {
            let p = (lift.elapsed / lift.duration).clamp(0.0, 1.0);
            let arc = (p * PI).sin();
            goal_pos.y += arc * lift.peak_height;
            if lift.flip_roll {
                goal_rot *= Quat::from_rotation_z(arc * PI);
            } else {
                goal_rot = Quat::from_rotation_y(lift.towards_yaw)
                    * Quat::from_rotation_x(-arc * lift.tilt_rad)
                    * Quat::from_rotation_z(PI);
            }
            goal_scale *= 1.0 + arc * 0.10;
        }

        tf.translation = tf.translation.lerp(goal_pos, lerp_t);
        tf.rotation = tf.rotation.slerp(goal_rot, lerp_t);
        tf.scale = tf.scale.lerp(goal_scale, lerp_t);

        if card.zone == CardZone::DrawDeck
            && let Some(children) = children
        {
            let desired_depth = ((card.stack_count as f32) * 0.0045).clamp(0.04, 0.24);
            let body_scale_y = desired_depth / CARD_HEIGHT;
            for child in children.iter() {
                if let Ok(mut body_tf) = deck_body_q.get_mut(child) {
                    body_tf.scale.y += (body_scale_y - body_tf.scale.y) * lerp_t;
                    body_tf.translation.y = CARD_HEIGHT * 0.5 + body_tf.scale.y * CARD_HEIGHT * 0.5;
                }
            }
        }
    }

    // Resolve aimed target from live presence or scene secondary_player_id.
    let aimed_target_pid = extras
        .presence
        .as_ref()
        .and_then(|p| crate::director::first_aimed_target(&p.states).map(|(pid, _)| pid))
        .or_else(|| scene.and_then(|sc| sc.secondary_player_id.clone()));

    let mut any_highlighted = false;
    let mut has_active_seat = false;
    let mut active_puck_pos = Vec3::new(0.0, TABLE_SURFACE_Y + 0.032, 0.0);
    let mut target_world_pos: Option<Vec3> = None;

    for (seat, mut tf, children) in &mut seats_q {
        if seat.is_highlighted {
            any_highlighted = true;
        }
        if aimed_target_pid.as_ref() == Some(&seat.player_id) {
            target_world_pos = Some(seat.anchor_pos);
        }
        if seat.is_active {
            has_active_seat = true;
            let dir = Vec3::new(-seat.anchor_pos.x, 0.0, -seat.anchor_pos.z).normalize_or(Vec3::Z);
            active_puck_pos = Vec3::new(
                seat.anchor_pos.x * 0.52 + dir.x * 0.35,
                TABLE_SURFACE_Y + 0.032,
                seat.anchor_pos.z * 0.52 + dir.z * 0.35,
            );
        }

        let my_pres = extras
            .presence
            .as_ref()
            .and_then(|p| p.get(&seat.player_id));
        let customizing = my_pres
            .is_some_and(|p| p.activity == platform_core::PresenceActivity::CustomizingAvatar);
        let peeking =
            my_pres.is_some_and(|p| p.activity == platform_core::PresenceActivity::PeekingCard);

        let phase = seat.seat_index as f32 * 0.9;
        let bob = if reduced {
            0.0
        } else if customizing {
            (elapsed * 7.0).sin().abs() * 0.18
        } else if seat.is_active {
            (elapsed * 4.2 + phase).sin().abs() * 0.09
        } else {
            (elapsed * 1.5 + phase).sin() * 0.022
        };
        let desired_pos = seat.anchor_pos + Vec3::Y * bob;
        tf.translation = tf.translation.lerp(desired_pos, lerp_t);

        let spin = if customizing && !reduced {
            (elapsed * 3.2).sin() * 0.55
        } else {
            0.0
        };
        let desired_rot = Quat::from_rotation_y(seat.yaw + spin);
        tf.rotation = tf.rotation.slerp(desired_rot, lerp_t);

        if let Some(children) = children {
            for child in children.iter() {
                if let Ok((hand, mut h_tf)) = hand_q.get_mut(child) {
                    let reach = if peeking {
                        Vec3::new(0.0, 0.12, 0.24)
                    } else if seat.is_active {
                        Vec3::new(0.0, 0.06 + (elapsed * 3.8 + hand.side).sin() * 0.035, 0.18)
                    } else {
                        Vec3::ZERO
                    };
                    h_tf.translation = h_tf.translation.lerp(hand.base_pos + reach, lerp_t);
                }
                if let Ok((_head, mut head_tf)) = head_q.get_mut(child) {
                    let (pitch, yaw_off) = if peeking {
                        (0.32, 0.0)
                    } else if my_pres.is_some_and(|p| {
                        matches!(
                            p.activity,
                            platform_core::PresenceActivity::BrowsingHand
                                | platform_core::PresenceActivity::HoldingCard
                        )
                    }) {
                        (0.18, (elapsed * 1.8).sin() * 0.14)
                    } else if seat.is_active {
                        (0.08, (elapsed * 1.1 + phase).sin() * 0.10)
                    } else {
                        (0.04, (elapsed * 0.65 + phase).sin() * 0.16)
                    };
                    let target_head_rot =
                        Quat::from_rotation_y(yaw_off) * Quat::from_rotation_x(pitch);
                    head_tf.rotation = head_tf.rotation.slerp(target_head_rot, lerp_t);
                }
            }
        }
    }

    // Dynamic chiaroscuro ambient dimming scaled smoothly by game tension!
    if let Some(ambient) = extras.ambient.as_deref_mut() {
        let target_brightness = if scene.is_none() {
            88.0
        } else if is_hazard {
            (46.0 - tension * 22.0).max(20.0)
        } else {
            (72.0 - tension * 34.0).max(32.0)
        };
        ambient.brightness += (target_brightness - ambient.brightness) * (1.0 - (-4.0 * dt).exp());
    }

    let base_spotlight = extras
        .theme_state
        .as_ref()
        .map(|s| s.resolved.spotlight_tint)
        .unwrap_or(DEFAULT_SPOTLIGHT_COLOR);
    let lamp_pulse = extras.choreo.as_ref().map(|c| c.lamp_pulse).unwrap_or(0.0);

    for (spot, mut tf, mut light) in &mut spotlight_q {
        let desired_pos = Vec3::new(spot.target_pos.x * 0.32, 5.45, spot.target_pos.z * 0.32);
        tf.translation = tf.translation.lerp(desired_pos, 1.0 - (-5.0 * dt).exp());
        let look = Transform::from_translation(tf.translation).looking_at(spot.target_pos, Vec3::Z);
        tf.rotation = tf.rotation.slerp(look.rotation, 1.0 - (-6.0 * dt).exp());

        light.intensity = 3_800_000.0 * (1.0 + tension * 0.35 + lamp_pulse * 0.60);
        light.outer_angle = 0.58 - tension * 0.14;
        if is_hazard || (any_highlighted && tension > 0.7) {
            let pulse = (elapsed * 5.5).sin() * 0.5 + 0.5;
            light.color = blend_colors(base_spotlight, HIGHLIGHT_PULSE_COLOR, 0.35 + pulse * 0.50);
        } else if any_highlighted {
            let pulse = (elapsed * 4.5).sin() * 0.5 + 0.5;
            light.color = blend_colors(base_spotlight, HIGHLIGHT_PULSE_COLOR, 0.25 + pulse * 0.35);
        } else {
            light.color = base_spotlight;
        }
    }

    // Secondary targeting spotlight & glowing reticle ring on aimed opponent / duel partner.
    for (mut tf, mut light) in &mut target_spot_q {
        if let Some(tpos) = target_world_pos {
            let desired_pos = Vec3::new(tpos.x * 0.45, 5.1, tpos.z * 0.45);
            tf.translation = tf.translation.lerp(desired_pos, 1.0 - (-7.0 * dt).exp());
            let look = Transform::from_translation(tf.translation).looking_at(tpos, Vec3::Z);
            tf.rotation = tf.rotation.slerp(look.rotation, 1.0 - (-8.0 * dt).exp());
            light.intensity += (2_600_000.0 - light.intensity) * (1.0 - (-8.0 * dt).exp());
        } else {
            light.intensity *= (1.0 - dt * 6.0).max(0.0);
        }
    }
    for (mut tf, mut vis) in &mut reticle_q {
        if let Some(tpos) = target_world_pos {
            *vis = Visibility::Visible;
            let pulse = 1.0 + (elapsed * 6.5).sin() * 0.08;
            tf.translation = tf
                .translation
                .lerp(Vec3::new(tpos.x, TABLE_SURFACE_Y + 0.04, tpos.z), lerp_t);
            tf.scale = Vec3::new(pulse, 0.4, pulse);
        } else {
            *vis = Visibility::Hidden;
        }
    }

    let show_dir = scene.is_some_and(|sc| sc.show_direction_ring);
    let dir_sign = match scene.map(|sc| sc.turn_direction).unwrap_or_default() {
        platform_core::TurnDirection::Clockwise => 1.0_f32,
        platform_core::TurnDirection::CounterClockwise => -1.0_f32,
    };
    let orbit_speed = if reduced { 0.0 } else { 0.55 * dir_sign };
    for (chev, mut tf, mut vis) in &mut chevron_q {
        *vis = if show_dir {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if !show_dir {
            continue;
        }
        let angle = elapsed * orbit_speed + (chev.index as f32 / 6.0) * TAU;
        let rx = 2.18_f32;
        let rz = 1.48_f32;
        let pos = Vec3::new(angle.cos() * rx, TABLE_SURFACE_Y + 0.022, angle.sin() * rz);
        let tangent = Vec3::new(
            -angle.sin() * rx * dir_sign,
            0.0,
            angle.cos() * rz * dir_sign,
        )
        .normalize_or(Vec3::X);
        tf.translation = pos;
        tf.rotation =
            Quat::from_rotation_y(tangent.x.atan2(tangent.z)) * Quat::from_rotation_x(FRAC_PI_2);
    }

    for (mut tf, mut vis) in &mut puck_q {
        *vis = if has_active_seat {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        tf.translation = tf
            .translation
            .lerp(active_puck_pos, 1.0 - (-6.0 * dt).exp());
    }

    let sway = if reduced {
        0.0
    } else {
        (elapsed * 0.85).sin() * 0.032 + lamp_pulse * 0.04
    };
    for mut tf in &mut lamp_q {
        tf.rotation = Quat::from_rotation_z(sway);
    }
}

type CameraFilter = (
    With<StudioCamera>,
    Without<SeatAvatarEntity>,
    Without<TableCardEntity>,
    Without<DeckStackBodyMarker>,
    Without<ActiveSeatSpotlight>,
    Without<TargetSpotlight>,
    Without<TargetReticleMarker>,
    Without<TurnChevronMarker>,
    Without<TurnPuckMarker>,
    Without<PendantLampMarker>,
    Without<crate::avatars::AvatarHandMarker>,
    Without<crate::avatars::AvatarHeadMarker>,
    Without<crate::choreography::FlyingCardAnim>,
    Without<crate::choreography::SlotPulseRing>,
);

/// Smart Hero Framing camera director delegating to [`crate::director::compute_directed_camera`].
pub fn update_studio_camera(
    time: Res<Time>,
    tv_state: Res<LatestTvState>,
    choreo: Option<Res<crate::choreography::ChoreographyState>>,
    settings: Option<Res<crate::settings::HostSettings>>,
    mut cam_q: Query<&mut Transform, CameraFilter>,
) {
    let dt = time.delta_secs().min(0.05);
    let elapsed = time.elapsed_secs();
    let follow_active = settings
        .as_ref()
        .map(|s| s.camera_follow_active)
        .unwrap_or(true);
    let reduced = settings.as_ref().map(|s| s.reduced_motion).unwrap_or(false);
    let lerp_t = if reduced {
        1.0
    } else {
        1.0 - (-3.8 * dt).exp()
    };

    let directed = crate::director::compute_directed_camera(
        tv_state.table_scene(),
        elapsed,
        follow_active,
        reduced,
    );
    let mut desired_pos = directed.position;
    let mut desired_look = directed.look_at;

    if let Some(ch) = choreo.as_ref() {
        if let Some(beat) = ch.focus_beat {
            let p = (beat.elapsed / beat.duration).clamp(0.0, 1.0);
            let w = (p * PI).sin() * beat.strength;
            desired_look = desired_look.lerp(beat.target, w);
            desired_pos = desired_pos.lerp(beat.target + Vec3::new(0.0, 3.2, 3.2), w * 0.65);
        }
        if !reduced && ch.shake_trauma > 0.005 {
            let amp = ch.shake_trauma * ch.shake_trauma * 0.28;
            desired_pos.x += (elapsed * 47.0).sin() * amp;
            desired_pos.y += (elapsed * 53.0).cos() * amp * 0.7;
        }
    }

    for mut tf in &mut cam_q {
        tf.translation = tf.translation.lerp(desired_pos, lerp_t);
        let look_rot = Transform::from_translation(tf.translation)
            .looking_at(desired_look, Vec3::Y)
            .rotation;
        tf.rotation = tf.rotation.slerp(look_rot, lerp_t);
    }
}

/// Computes the seat avatar and card-zone poses evenly around the elliptical felt table facing inward.
pub fn compute_seat_pose(seat_index: usize, total_seats: usize) -> SeatPose {
    let total = total_seats.max(1);
    let angle = seat_angle(seat_index, total);
    let anchor_pos = Vec3::new(
        angle.sin() * AVATAR_RING_RADIUS_X,
        0.0,
        angle.cos() * AVATAR_RING_RADIUS_Z,
    );
    let card_anchor_pos = Vec3::new(
        angle.sin() * CARD_RING_RADIUS_X,
        TABLE_SURFACE_Y,
        angle.cos() * CARD_RING_RADIUS_Z,
    );
    let forward = Vec3::new(-anchor_pos.x, 0.0, -anchor_pos.z).normalize_or(Vec3::NEG_Z);
    let right = forward.cross(Vec3::Y).normalize_or(Vec3::X);
    let yaw = forward.x.atan2(forward.z);

    SeatPose {
        seat_index,
        angle,
        anchor_pos,
        card_anchor_pos,
        forward,
        right,
        yaw,
    }
}

/// Computes deterministic 3D placements for a seat's cards across all four [`SeatCardLayout`] modes.
pub fn compute_seat_card_placements(
    pose: &SeatPose,
    layout: SeatCardLayout,
    cards: &[SceneCard],
    total_seats: usize,
) -> Vec<CardPlacement> {
    let n = cards.len();
    if n == 0 {
        return Vec::new();
    }

    let base_scale = match total_seats {
        0..=4 => 1.0,
        5..=6 => 0.86,
        _ => 0.72,
    };

    match layout {
        SeatCardLayout::Row => {
            let max_span = match total_seats {
                0..=2 => 4.2,
                3..=4 => 2.75,
                5..=6 => 1.95,
                _ => 1.48,
            };
            let desired_step = CARD_WIDTH * base_scale * 1.12;
            let col_step = if n > 1 {
                desired_step.min(max_span / (n - 1) as f32)
            } else {
                0.0
            };
            let card_scale = if n > 1 {
                (col_step / (CARD_WIDTH * 1.06))
                    .min(base_scale)
                    .clamp(0.42, 1.0)
            } else {
                base_scale
            };

            cards
                .iter()
                .enumerate()
                .map(|(idx, card)| {
                    let offset = (idx as f32 - (n as f32 - 1.0) * 0.5) * col_step;
                    let lift = TABLE_SURFACE_Y
                        + CARD_HEIGHT * 0.5 * card_scale
                        + 0.008
                        + if card.face_up { 0.012 } else { 0.0 };
                    let pos = pose.card_anchor_pos * Vec3::new(1.0, 0.0, 1.0)
                        + pose.right * offset
                        + Vec3::Y * lift;
                    let flip = if card.face_up {
                        Quat::IDENTITY
                    } else {
                        Quat::from_rotation_z(PI)
                    };
                    CardPlacement {
                        position: pos,
                        rotation: Quat::from_rotation_y(pose.yaw) * flip,
                        scale: Vec3::splat(card_scale),
                    }
                })
                .collect()
        }
        SeatCardLayout::Grid { cols, rows } => {
            let eff_cols = (cols as usize).max(1);
            let eff_rows = (rows as usize).max(1).max(n.div_ceil(eff_cols));
            let max_width = match total_seats {
                0..=4 => 2.65,
                5..=6 => 2.05,
                _ => 1.62,
            };
            let max_depth = match total_seats {
                0..=4 => 2.15,
                5..=6 => 1.80,
                _ => 1.58,
            };
            let fit_w = max_width / (eff_cols as f32 * CARD_WIDTH * 1.12);
            let fit_d = max_depth / (eff_rows as f32 * CARD_LENGTH * 1.10);
            let card_scale = base_scale.min(fit_w).min(fit_d).clamp(0.40, 1.0);
            let col_step = CARD_WIDTH * card_scale * 1.12;
            let row_step = CARD_LENGTH * card_scale * 1.10;

            cards
                .iter()
                .enumerate()
                .map(|(idx, card)| {
                    let col = idx % eff_cols;
                    let row = idx / eff_cols;
                    let col_offset = (col as f32 - (eff_cols as f32 - 1.0) * 0.5) * col_step;
                    let row_offset = (row as f32 - (eff_rows as f32 - 1.0) * 0.5) * row_step;
                    let lift = TABLE_SURFACE_Y
                        + CARD_HEIGHT * 0.5 * card_scale
                        + 0.008
                        + if card.face_up { 0.012 } else { 0.0 };
                    // Row 0 sits closer to the table center (+forward); last row sits closest to the player.
                    let pos = pose.card_anchor_pos * Vec3::new(1.0, 0.0, 1.0)
                        + pose.right * col_offset
                        - pose.forward * row_offset
                        + Vec3::Y * lift;
                    let flip = if card.face_up {
                        Quat::IDENTITY
                    } else {
                        Quat::from_rotation_z(PI)
                    };
                    CardPlacement {
                        position: pos,
                        rotation: Quat::from_rotation_y(pose.yaw) * flip,
                        scale: Vec3::splat(card_scale),
                    }
                })
                .collect()
        }
        SeatCardLayout::Fan => {
            let max_arc = ((n.saturating_sub(1) as f32) * 0.11).min(0.95);
            let max_lateral = match total_seats {
                0..=4 => 0.90,
                5..=6 => 0.72,
                _ => 0.58,
            };
            let span_lateral = ((n.saturating_sub(1) as f32) * 0.12 * base_scale).min(max_lateral);
            let card_scale = (base_scale * 0.95).clamp(0.55, 1.0);

            cards
                .iter()
                .enumerate()
                .map(|(idx, card)| {
                    let t = if n <= 1 {
                        0.0
                    } else {
                        (idx as f32 / (n - 1) as f32) * 2.0 - 1.0
                    };
                    let fan_angle = t * max_arc * 0.5;
                    let lateral = t * span_lateral;
                    let radial_bow = -(t * t) * 0.14 * card_scale;
                    let lift = TABLE_SURFACE_Y
                        + CARD_HEIGHT * 0.5 * card_scale
                        + 0.010
                        + (idx as f32) * 0.004;
                    let pos = pose.card_anchor_pos * Vec3::new(1.0, 0.0, 1.0)
                        + pose.right * lateral
                        + pose.forward * radial_bow
                        + Vec3::Y * lift;
                    let flip = if card.face_up {
                        Quat::IDENTITY
                    } else {
                        Quat::from_rotation_z(PI)
                    };
                    CardPlacement {
                        position: pos,
                        rotation: Quat::from_rotation_y(pose.yaw - fan_angle) * flip,
                        scale: Vec3::splat(card_scale),
                    }
                })
                .collect()
        }
        SeatCardLayout::Stack => {
            let card_scale = base_scale.clamp(0.55, 1.0);
            let per_card_lift = (CARD_HEIGHT * card_scale * 0.92 + 0.002).min(0.032);
            cards
                .iter()
                .enumerate()
                .map(|(idx, card)| {
                    let lift = (idx as f32 * per_card_lift).min(0.36);
                    let twist = (idx as f32 * 1.618).sin() * 0.04;
                    let pos = pose.card_anchor_pos * Vec3::new(1.0, 0.0, 1.0)
                        + Vec3::Y
                            * (TABLE_SURFACE_Y + CARD_HEIGHT * 0.5 * card_scale + 0.008 + lift);
                    let flip = if card.face_up {
                        Quat::IDENTITY
                    } else {
                        Quat::from_rotation_z(PI)
                    };
                    CardPlacement {
                        position: pos,
                        rotation: Quat::from_rotation_y(pose.yaw + twist) * flip,
                        scale: Vec3::splat(card_scale),
                    }
                })
                .collect()
        }
    }
}

/// Computes deterministic non-overlapping center table placements for `TableSceneSpec::center_cards`
/// (e.g. Wizard current trick, Skyjo drawn card).
pub fn compute_center_card_placements(
    cards: &[SceneCard],
    has_deck_or_discard: bool,
) -> Vec<CardPlacement> {
    let n = cards.len();
    if n == 0 {
        return Vec::new();
    }

    let z_pos = if has_deck_or_discard { 0.34 } else { 0.0 };
    let max_span = 2.85;
    let desired_step: f32 = 0.56;
    let col_step = if n > 1 {
        desired_step.min(max_span / (n - 1) as f32)
    } else {
        0.0
    };
    let card_scale = if n > 1 {
        (col_step / (CARD_WIDTH * 1.08)).min(0.98).clamp(0.55, 1.0)
    } else {
        1.0
    };

    cards
        .iter()
        .enumerate()
        .map(|(idx, card)| {
            let x = (idx as f32 - (n as f32 - 1.0) * 0.5) * col_step;
            let lift = TABLE_SURFACE_Y + CARD_HEIGHT * 0.5 * card_scale + 0.018;
            let flip = if card.face_up {
                Quat::IDENTITY
            } else {
                Quat::from_rotation_z(PI)
            };
            let gentle_yaw = if n > 1 {
                ((idx as f32 - (n as f32 - 1.0) * 0.5) * -0.025).clamp(-0.12, 0.12)
            } else {
                0.0
            };
            CardPlacement {
                position: Vec3::new(x, lift, z_pos),
                rotation: Quat::from_rotation_y(gentle_yaw) * flip,
                scale: Vec3::splat(card_scale),
            }
        })
        .collect()
}

fn build_desired_seats(
    snapshot: &TvSnapshot,
    scene: Option<&TableSceneSpec>,
) -> Vec<SeatAvatarEntity> {
    let conn_map: HashMap<&PlayerId, bool> = snapshot
        .room
        .players
        .iter()
        .map(|p| (&p.id, p.connected))
        .collect();
    let profile_map: HashMap<&PlayerId, &platform_core::PlayerAvatar> = snapshot
        .room
        .players
        .iter()
        .chain(snapshot.room.spectators.iter())
        .map(|p| (&p.id, &p.avatar_profile))
        .collect();

    if let Some(scene) = scene {
        let count = scene.seats.len().max(1);
        scene
            .seats
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                let pose = compute_seat_pose(idx, count);
                let avatar_profile = profile_map
                    .get(&s.player_id)
                    .copied()
                    .cloned()
                    .unwrap_or_else(|| platform_core::PlayerAvatar::from_avatar_id(s.avatar));
                SeatAvatarEntity {
                    player_id: s.player_id.clone(),
                    seat_index: idx,
                    name: s.name.clone(),
                    avatar_id: s.avatar,
                    avatar_profile,
                    is_active: s.is_active,
                    is_highlighted: s.is_highlighted,
                    status_badge: s.status_badge.clone(),
                    is_bot: s.is_bot,
                    connected: conn_map.get(&s.player_id).copied().unwrap_or(s.connected),
                    anchor_pos: pose.anchor_pos,
                    yaw: pose.yaw,
                }
            })
            .collect()
    } else {
        let count = snapshot.room.players.len().max(1);
        snapshot
            .room
            .players
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let pose = compute_seat_pose(idx, count);
                SeatAvatarEntity {
                    player_id: p.id.clone(),
                    seat_index: idx,
                    name: p.name.clone(),
                    avatar_id: p.avatar,
                    avatar_profile: p.avatar_profile.clone(),
                    is_active: p.is_host,
                    is_highlighted: false,
                    status_badge: p.is_host.then(|| "HOST".to_owned()),
                    is_bot: p.is_bot,
                    connected: p.connected,
                    anchor_pos: pose.anchor_pos,
                    yaw: pose.yaw,
                }
            })
            .collect()
    }
}

fn build_desired_cards(scene: Option<&TableSceneSpec>) -> Vec<TableCardEntity> {
    let Some(scene) = scene else {
        return Vec::new();
    };

    let mut cards = Vec::new();
    let has_center = !scene.center_cards.is_empty();
    let has_deck_or_discard = scene.deck_count > 0 || scene.discard_count > 0;
    let pile_z = if has_center { -0.52 } else { 0.0 };

    if scene.deck_count > 0 {
        let stack_lift = (scene.deck_count as f32 * 0.0045).clamp(0.04, 0.24);
        let back_key = if scene.deck_back_key.is_empty() {
            "back".to_owned()
        } else {
            scene.deck_back_key.clone()
        };
        cards.push(TableCardEntity {
            zone: CardZone::DrawDeck,
            owner_id: None,
            card_key: back_key,
            label: String::new(),
            sublabel: None,
            accent_hex: "#2d3561".to_owned(),
            secondary_accent_hex: None,
            face_up: false,
            target_pos: Vec3::new(-0.52, TABLE_SURFACE_Y + 0.032 + stack_lift, pile_z),
            target_rot: Quat::from_rotation_z(PI),
            target_scale: Vec3::ONE,
            stack_count: scene.deck_count,
        });
    }

    if scene.discard_count > 0 || scene.discard_top.is_some() {
        let top = scene
            .discard_top
            .clone()
            .unwrap_or_else(|| SceneCard::face_down(None));
        let rot = if top.face_up {
            Quat::from_rotation_x(0.28) * Quat::from_rotation_y(-0.04)
        } else {
            Quat::from_rotation_z(PI)
        };
        cards.push(TableCardEntity {
            zone: CardZone::DiscardPile,
            owner_id: top.owner_id,
            card_key: top.card_key,
            label: top.label,
            sublabel: top.sublabel,
            accent_hex: top.accent_hex,
            secondary_accent_hex: top.secondary_accent_hex,
            face_up: top.face_up,
            target_pos: Vec3::new(0.52, TABLE_SURFACE_Y + 0.065, pile_z),
            target_rot: rot,
            target_scale: Vec3::splat(1.06),
            stack_count: scene.discard_count.max(1),
        });
    }

    // Dedicated upright Trump pedestal card (Wizard!)
    if let Some(trump) = scene.trump_card.as_ref() {
        let (t_pos, t_rot, t_scale) = crate::director::trump_stand_pose();
        cards.push(TableCardEntity {
            zone: CardZone::TrumpStand,
            owner_id: trump.owner_id.clone(),
            card_key: trump.card_key.clone(),
            label: trump.label.clone(),
            sublabel: trump.sublabel.clone(),
            accent_hex: trump.accent_hex.clone(),
            secondary_accent_hex: trump.secondary_accent_hex.clone(),
            face_up: trump.face_up,
            target_pos: t_pos,
            target_rot: t_rot,
            target_scale: t_scale,
            stack_count: 1,
        });
    }

    let center_placements =
        compute_center_card_placements(&scene.center_cards, has_deck_or_discard);
    let total_seats = scene.seats.len().max(1);
    for (index, (card, placement)) in scene.center_cards.iter().zip(center_placements).enumerate() {
        let (target_pos, target_rot, target_scale) = if card.is_selected
            && let Some(owner) = card.owner_id.as_ref()
            && let Some(seat_idx) = scene.seats.iter().position(|s| &s.player_id == owner)
        {
            let pose = compute_seat_pose(seat_idx, total_seats);
            let pos = pose.card_anchor_pos - pose.forward * 0.25 + Vec3::Y * 0.78;
            let rot = crate::director::camera_readable_card_rot(0.75, card.face_up);
            (pos, rot, Vec3::splat(1.10))
        } else if scene.stage_mode == platform_core::StageMode::TrickArena
            && let Some(owner) = card.owner_id.as_ref()
            && let Some(seat_idx) = scene.seats.iter().position(|s| &s.player_id == owner)
        {
            let pose = compute_seat_pose(seat_idx, total_seats);
            let toward = Vec3::new(pose.anchor_pos.x * 0.14, 0.0, pose.anchor_pos.z * 0.14);
            (
                placement.position + toward + Vec3::Y * 0.18,
                crate::director::camera_readable_card_rot(0.55, card.face_up),
                placement.scale * 1.10,
            )
        } else {
            let lift = if card.is_selected || card.is_highlighted {
                Vec3::Y * 0.22
            } else {
                Vec3::Y * 0.10
            };
            let scale_mul = if card.is_selected || card.is_highlighted {
                1.16
            } else {
                1.04
            };
            (
                placement.position + lift,
                crate::director::camera_readable_card_rot(0.42, card.face_up),
                placement.scale * scale_mul,
            )
        };
        cards.push(TableCardEntity {
            zone: CardZone::CenterCard { index },
            owner_id: card.owner_id.clone(),
            card_key: card.card_key.clone(),
            label: card.label.clone(),
            sublabel: card.sublabel.clone(),
            accent_hex: card.accent_hex.clone(),
            secondary_accent_hex: card.secondary_accent_hex.clone(),
            face_up: card.face_up,
            target_pos,
            target_rot,
            target_scale,
            stack_count: 1,
        });
    }

    for (seat_index, seat) in scene.seats.iter().enumerate() {
        let pose = compute_seat_pose(seat_index, total_seats);
        let placements = compute_seat_card_placements(&pose, seat.layout, &seat.cards, total_seats);
        let use_hero_grid = seat.is_active
            && scene.stage_mode == platform_core::StageMode::ActiveHeroGrid
            && matches!(seat.layout, SeatCardLayout::Grid { .. });
        let use_hero_lane =
            seat.is_active && scene.stage_mode == platform_core::StageMode::EscalationLane;
        let is_fan = seat.layout == SeatCardLayout::Fan;
        let seat_card_count = seat.cards.len();

        for (slot_index, (card, placement)) in seat.cards.iter().zip(placements).enumerate() {
            let (mut target_pos, target_rot, mut target_scale) = if use_hero_grid {
                if let SeatCardLayout::Grid { cols, rows } = seat.layout {
                    crate::director::compute_hero_grid_placement(
                        slot_index,
                        cols as usize,
                        rows as usize,
                    )
                } else {
                    (placement.position, placement.rotation, placement.scale)
                }
            } else if use_hero_lane {
                crate::director::compute_hero_lane_placement(slot_index, seat_card_count)
            } else if is_fan {
                crate::director::compute_held_fan_placement(
                    &pose,
                    slot_index,
                    seat_card_count,
                    total_seats,
                    card.face_up,
                )
            } else if crate::director::should_orient_card_for_tv(scene.stage_mode, card) {
                (
                    placement.position + Vec3::Y * 0.08,
                    crate::director::camera_readable_card_rot(0.42, true),
                    placement.scale * 1.04,
                )
            } else {
                (placement.position, placement.rotation, placement.scale)
            };

            if card.is_selected || card.is_highlighted {
                target_pos += Vec3::Y * 0.14;
                target_scale *= 1.10;
            }

            cards.push(TableCardEntity {
                zone: CardZone::PlayerSlot {
                    seat_index,
                    slot_index,
                },
                owner_id: card
                    .owner_id
                    .clone()
                    .or_else(|| Some(seat.player_id.clone())),
                card_key: card.card_key.clone(),
                label: card.label.clone(),
                sublabel: card.sublabel.clone(),
                accent_hex: card.accent_hex.clone(),
                secondary_accent_hex: card.secondary_accent_hex.clone(),
                face_up: card.face_up,
                target_pos,
                target_rot,
                target_scale,
                stack_count: 1,
            });
        }
    }

    cards
}

/// Distributes player seats across the visible far/side arc for 1–4 seats (zero cropped avatars!)
/// and symmetrically around the full ellipse for 5–8 seats.
fn seat_angle(seat_index: usize, total: usize) -> f32 {
    crate::director::visible_arc_angle(seat_index, total)
}

fn avatar_color(avatar: AvatarId, connected: bool) -> Color {
    let rgb = avatar.clamped().rgb;
    let dim = if connected { 1.0 } else { 0.35 };
    Color::srgb(
        (rgb[0] as f32 / 255.0) * dim,
        (rgb[1] as f32 / 255.0) * dim,
        (rgb[2] as f32 / 255.0) * dim,
    )
}

fn avatar_emissive(avatar: AvatarId, active: bool, connected: bool) -> LinearRgba {
    let rgb = avatar.clamped().rgb;
    let gain = if !connected {
        0.05
    } else if active {
        2.8
    } else {
        1.1
    };
    LinearRgba::new(
        (rgb[0] as f32 / 255.0) * gain,
        (rgb[1] as f32 / 255.0) * gain,
        (rgb[2] as f32 / 255.0) * gain,
        1.0,
    )
}

#[allow(clippy::too_many_arguments)]
fn update_seat_visuals(
    commands: &mut Commands,
    children: &Children,
    seat: &SeatAvatarEntity,
    avatar_changed: bool,
    assets: &StudioAssets,
    materials: &mut Assets<StandardMaterial>,
    body_marker_q: &Query<&MeshMaterial3d<StandardMaterial>, With<AvatarBodyMarker>>,
    ring_marker_q: &Query<&MeshMaterial3d<StandardMaterial>, With<AvatarPedestalRingMarker>>,
    halo_q: &Query<Entity, With<AvatarHaloMarker>>,
    beacon_q: &Query<Entity, With<AvatarBeaconMarker>>,
) {
    let base_col = avatar_color(seat.avatar_id, seat.connected);
    let emissive = avatar_emissive(seat.avatar_id, seat.is_active, seat.connected);

    for child in children.iter() {
        if avatar_changed
            && let Ok(mat_handle) = body_marker_q.get(child)
            && let Some(mut mat) = materials.get_mut(&mat_handle.0)
        {
            mat.base_color = base_col;
        }
        if let Ok(mat_handle) = ring_marker_q.get(child)
            && let Some(mut mat) = materials.get_mut(&mat_handle.0)
        {
            mat.base_color = base_col;
            mat.emissive = emissive;
        }
        if halo_q.contains(child) {
            commands.entity(child).insert((
                if seat.is_active {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                },
                MeshMaterial3d(if seat.is_active {
                    assets.halo_active_mat.clone()
                } else {
                    assets.halo_idle_mat.clone()
                }),
            ));
        }
        if beacon_q.contains(child) {
            commands.entity(child).insert(if seat.is_highlighted {
                Visibility::Visible
            } else {
                Visibility::Hidden
            });
        }
    }
}

fn attach_card_visuals(
    commands: &mut Commands,
    parent: Entity,
    zone: CardZone,
    assets: &StudioAssets,
    face_mat: Handle<StandardMaterial>,
    back_mat: Handle<StandardMaterial>,
) {
    commands.entity(parent).with_children(|p| {
        // Top card slab always stays normal CARD_HEIGHT so its printed face/back caps NEVER get occluded!
        spawn_child_mesh(
            p,
            assets.card_slab_mesh.clone(),
            assets.card_edge_mat.clone(),
            Transform::IDENTITY,
            CardVisualSlabMarker,
        );
        // Printed front face on +Y
        spawn_child_mesh(
            p,
            assets.card_cap_mesh.clone(),
            face_mat,
            Transform::from_xyz(0.0, CARD_HEIGHT * 0.5 + 0.002, 0.0),
            CardFaceCapMarker,
        );
        // Patterned card back on -Y (visible when card is rotated Z=PI face-down)
        spawn_child_mesh(
            p,
            assets.card_cap_mesh.clone(),
            back_mat,
            Transform::from_xyz(0.0, -(CARD_HEIGHT * 0.5 + 0.002), 0.0)
                .with_rotation(Quat::from_rotation_z(PI)),
            CardBackCapMarker,
        );

        // Separate stack thickness strictly on the bottom (+Y in face-down local frame = toward table!)
        if zone == CardZone::DrawDeck {
            spawn_child_mesh(
                p,
                assets.card_slab_mesh.clone(),
                assets.card_edge_mat.clone(),
                Transform::from_xyz(0.0, CARD_HEIGHT * 1.5, 0.0),
                DeckStackBodyMarker,
            );
        } else if zone == CardZone::DiscardPile {
            for (dy, yaw) in [(-0.022, 0.14), (-0.042, -0.18)] {
                spawn_child_mesh(
                    p,
                    assets.card_slab_mesh.clone(),
                    assets.card_edge_mat.clone(),
                    Transform::from_xyz(0.0, dy, 0.0).with_rotation(Quat::from_rotation_y(yaw)),
                    (),
                );
            }
        }
    });
}

pub(crate) fn make_built_mesh(meshes: &mut Assets<Mesh>, mesh: Mesh) -> Handle<Mesh> {
    #[cfg(feature = "solari")]
    let mesh = {
        let mut m = mesh;
        let _ = m.generate_tangents();
        m.enable_raytracing = true;
        m
    };
    meshes.add(mesh)
}

pub(crate) fn make_mesh(meshes: &mut Assets<Mesh>, shape: impl Meshable) -> Handle<Mesh> {
    make_built_mesh(meshes, shape.mesh().build())
}

fn spawn_static_mesh(
    commands: &mut Commands,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    transform: Transform,
) -> Entity {
    let entity = commands
        .spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material), transform))
        .id();
    #[cfg(feature = "solari")]
    commands
        .entity(entity)
        .insert(bevy::solari::prelude::RaytracingMesh3d(mesh));
    entity
}

pub(crate) fn spawn_child_mesh(
    parent: &mut ChildSpawnerCommands,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    transform: Transform,
    marker: impl Bundle,
) {
    #[cfg(feature = "solari")]
    parent.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material),
        bevy::solari::prelude::RaytracingMesh3d(mesh),
        transform,
        marker,
    ));
    #[cfg(not(feature = "solari"))]
    parent.spawn((Mesh3d(mesh), MeshMaterial3d(material), transform, marker));
}

#[cfg(test)]
mod tests {
    use super::*;
    use platform_core::{
        PlayerInfo, PlayerRole, RoomCode, RoomSnapshot, RoomStatus, SceneSeat, SceneStanding,
        VisualPackTheme,
    };
    use std::collections::BTreeMap;

    fn valid_tiny_1x1_png() -> Vec<u8> {
        fn crc32(data: &[u8]) -> u32 {
            let mut crc = 0xFFFF_FFFFu32;
            for &b in data {
                crc ^= b as u32;
                for _ in 0..8 {
                    let mask = (crc & 1).wrapping_neg();
                    crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
                }
            }
            !crc
        }
        fn push_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend_from_slice(chunk_type);
            out.extend_from_slice(data);
            let mut crc_buf = Vec::with_capacity(4 + data.len());
            crc_buf.extend_from_slice(chunk_type);
            crc_buf.extend_from_slice(data);
            out.extend_from_slice(&crc32(&crc_buf).to_be_bytes());
        }
        fn adler32(data: &[u8]) -> u32 {
            let (mut a, mut b) = (1u32, 0u32);
            for &byte in data {
                a = (a + byte as u32) % 65521;
                b = (b + a) % 65521;
            }
            (b << 16) | a
        }

        let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        // IHDR: 1x1, 8-bit RGBA
        push_chunk(&mut png, b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0]);
        // Raw scanline: filter=0, R=255, G=0, B=0, A=255
        let raw = [0u8, 255, 0, 0, 255];
        // Uncompressed zlib stream wrapping raw scanline
        let mut zlib = vec![0x78, 0x01, 0x01];
        let len = raw.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(&raw);
        zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
        push_chunk(&mut png, b"IDAT", &zlib);
        push_chunk(&mut png, b"IEND", &[]);
        png
    }

    fn sample_players(n: usize) -> Vec<PlayerInfo> {
        (0..n)
            .map(|i| PlayerInfo {
                id: PlayerId(format!("p{i}")),
                name: format!("Player {}", i + 1),
                avatar: AvatarId(i as u8),
                avatar_profile: platform_core::PlayerAvatar::default(),
                is_host: i == 0,
                is_bot: i > 0,
                connected: true,
                role: PlayerRole::Player,
            })
            .collect()
    }

    fn sample_pack(id: &str, felt: Option<&str>, spot: Option<&str>) -> VisualPackSummary {
        let mut cards = BTreeMap::new();
        cards.insert("rank_7".to_owned(), format!("/packs/{id}/cards/rank_7.png"));
        cards.insert("back".to_owned(), format!("/packs/{id}/cards/back.png"));
        VisualPackSummary {
            id: id.to_owned(),
            name: format!("Pack {id}"),
            author: "Tester".to_owned(),
            version: "1.0.0".to_owned(),
            description: "Test pack".to_owned(),
            game_id: None,
            cards,
            sfx: BTreeMap::new(),
            backdrop_url: None,
            font_url: None,
            css_url: None,
            theme: Some(VisualPackTheme {
                table_felt: felt.map(str::to_owned),
                spotlight_tint: spot.map(str::to_owned),
                ..default()
            }),
            strings: None,
            preset_ids: Vec::new(),
            revision: 1,
        }
    }

    fn base_snapshot(
        status: RoomStatus,
        players: Vec<PlayerInfo>,
        scene: Option<TableSceneSpec>,
        active_pack: Option<VisualPackSummary>,
    ) -> TvSnapshot {
        let visual_packs = active_pack.iter().cloned().collect();
        let mut active_packs = BTreeMap::new();
        if let Some(pack) = &active_pack {
            active_packs.insert("skyjo".to_owned(), pack.id.clone());
        }
        TvSnapshot {
            host_urls: vec!["http://192.168.1.10:8080".into()],
            mdns_url: Some("http://play.local:8080".into()),
            primary_join_url: "http://192.168.1.10:8080".into(),
            qr_svg: String::new(),
            room: RoomSnapshot {
                room_code: RoomCode("PLAY".into()),
                status,
                selected_game_id: Some(
                    scene
                        .as_ref()
                        .map(|s| s.game_id.clone())
                        .unwrap_or_else(|| "skyjo".to_owned()),
                ),
                active_rules: BTreeMap::new(),
                active_preset_id: None,
                active_packs,
                max_seats: 8,
                players,
                spectators: Vec::new(),
            },
            game_catalog: Vec::new(),
            presets: Vec::new(),
            visual_packs,
            active_pack,
            active_game_view: None,
            table_scene: scene,
            recent_events: Vec::new(),
        }
    }

    #[test]
    fn eight_seat_elliptical_ring_has_distinct_inward_facing_non_overlapping_seats() {
        let poses: Vec<SeatPose> = (0..8).map(|i| compute_seat_pose(i, 8)).collect();
        assert_eq!(poses.len(), 8);

        for (i, pose) in poses.iter().enumerate() {
            // Check exact ellipse equation for avatar anchor.
            let norm = (pose.anchor_pos.x / AVATAR_RING_RADIUS_X).powi(2)
                + (pose.anchor_pos.z / AVATAR_RING_RADIUS_Z).powi(2);
            assert!((norm - 1.0).abs() < 1e-4, "seat {i} must lie on ellipse");

            // Local +Z after rotating by yaw must point strictly toward table center.
            let facing = Quat::from_rotation_y(pose.yaw) * Vec3::Z;
            let to_center = Vec3::new(-pose.anchor_pos.x, 0.0, -pose.anchor_pos.z).normalize();
            assert!(
                facing.dot(to_center) > 0.999,
                "seat {i} must face inward toward table center"
            );

            // Card anchor must lie inside table felt ellipse.
            let card_norm = (pose.card_anchor_pos.x / TABLE_RADIUS_X).powi(2)
                + (pose.card_anchor_pos.z / TABLE_RADIUS_Z).powi(2);
            assert!(
                card_norm < 0.60,
                "seat {i} cards must stay cleanly inside table"
            );

            for (j, other) in poses.iter().enumerate() {
                if i == j {
                    continue;
                }
                let seat_dist = pose.anchor_pos.distance(other.anchor_pos);
                assert!(
                    seat_dist > 3.5,
                    "seats {i} and {j} are too close: {seat_dist}"
                );
                let zone_dist = pose.card_anchor_pos.distance(other.card_anchor_pos);
                assert!(
                    zone_dist > 2.0,
                    "card zones {i} and {j} are too close: {zone_dist}"
                );
            }
        }

        // Verify 8 seats each holding a 4-card Row have zero XZ overlap across ALL 32 cards.
        let row_cards = vec![SceneCard::face_down(None); 4];
        let mut all_row_placements = Vec::new();
        for pose in &poses {
            let p = compute_seat_card_placements(pose, SeatCardLayout::Row, &row_cards, 8);
            all_row_placements.extend(p);
        }
        assert_eq!(all_row_placements.len(), 32);
        for i in 0..all_row_placements.len() {
            for j in (i + 1)..all_row_placements.len() {
                let a = &all_row_placements[i];
                let b = &all_row_placements[j];
                let dist =
                    Vec2::new(a.position.x - b.position.x, a.position.z - b.position.z).length();
                let min_width = (CARD_WIDTH * a.scale.x + CARD_WIDTH * b.scale.x) * 0.5;
                assert!(
                    dist >= min_width,
                    "row cards {i} and {j} overlap: dist={dist} < min={min_width}"
                );
            }
        }
    }

    #[test]
    fn skyjo_4x3_grid_places_12_cards_in_3_rows_by_4_cols_without_overlap() {
        let pose = compute_seat_pose(0, 8);
        let cards: Vec<SceneCard> = (0..12)
            .map(|i| SceneCard::face_up(format!("val_{i}"), i.to_string(), None, "#00c6ff", None))
            .collect();
        let placements = compute_seat_card_placements(
            &pose,
            SeatCardLayout::Grid { cols: 4, rows: 3 },
            &cards,
            8,
        );
        assert_eq!(placements.len(), 12);

        // Project onto seat (right, forward) axes and confirm 4 distinct columns and 3 distinct rows.
        let mut cols = Vec::new();
        let mut rows = Vec::new();
        for p in &placements {
            let rel = p.position - pose.card_anchor_pos;
            let c = (rel.dot(pose.right) * 100.0).round() as i32;
            let r = (rel.dot(pose.forward) * 100.0).round() as i32;
            if !cols.contains(&c) {
                cols.push(c);
            }
            if !rows.contains(&r) {
                rows.push(r);
            }
        }
        assert_eq!(cols.len(), 4, "expected 4 distinct columns, got {cols:?}");
        assert_eq!(rows.len(), 3, "expected 3 distinct rows, got {rows:?}");

        // Verify zero pairwise overlap within the 12-card grid.
        for i in 0..placements.len() {
            for j in (i + 1)..placements.len() {
                let a = &placements[i];
                let b = &placements[j];
                let rel = b.position - a.position;
                let dx = rel.dot(pose.right).abs();
                let dz = rel.dot(pose.forward).abs();
                let min_dx = CARD_WIDTH * a.scale.x;
                let min_dz = CARD_LENGTH * a.scale.z;
                assert!(
                    dx >= min_dx || dz >= min_dz,
                    "grid cards {i} and {j} overlap: dx={dx}, dz={dz}"
                );
            }
        }
    }

    #[test]
    fn cabo_row_and_fan_and_stack_layouts_produce_valid_distinct_placements() {
        let pose = compute_seat_pose(1, 4);
        let cards = vec![SceneCard::face_down(None); 4];

        let row = compute_seat_card_placements(&pose, SeatCardLayout::Row, &cards, 4);
        assert_eq!(row.len(), 4);
        let proj: Vec<f32> = row
            .iter()
            .map(|p| (p.position - pose.card_anchor_pos).dot(pose.right))
            .collect();
        assert!(proj.windows(2).all(|w| w[1] > w[0] + CARD_WIDTH * 0.99));

        let fan = compute_seat_card_placements(&pose, SeatCardLayout::Fan, &cards, 4);
        assert_eq!(fan.len(), 4);
        assert!(
            fan.windows(2).all(|w| w[1].position.y > w[0].position.y),
            "fan cards should step upward to prevent Z-fighting"
        );
        assert_ne!(fan[0].rotation, fan[3].rotation);

        let stack = compute_seat_card_placements(&pose, SeatCardLayout::Stack, &cards, 4);
        assert_eq!(stack.len(), 4);
        assert!(
            stack.windows(2).all(|w| w[1].position.y > w[0].position.y),
            "stack cards must climb vertically"
        );
    }

    #[test]
    fn wizard_center_trick_cards_layout_is_centered_and_non_overlapping() {
        let trick: Vec<SceneCard> = (0..6)
            .map(|i| {
                SceneCard::face_up(format!("suit_{i}"), format!("W{i}"), None, "#7c3aed", None)
            })
            .collect();
        let placements = compute_center_card_placements(&trick, true);
        assert_eq!(placements.len(), 6);

        let avg_x = placements.iter().map(|p| p.position.x).sum::<f32>() / placements.len() as f32;
        assert!(
            avg_x.abs() < 1e-4,
            "center trick must be horizontally centered"
        );
        assert!(
            placements.iter().all(|p| p.position.z > 0.0),
            "center trick shifts forward clear of draw/discard piles"
        );
        for w in placements.windows(2) {
            let dx = w[1].position.x - w[0].position.x;
            assert!(
                dx >= CARD_WIDTH * w[0].scale.x,
                "adjacent trick cards overlap: dx={dx}"
            );
        }
    }

    #[test]
    fn card_material_cache_decodes_png_caches_hits_falls_back_and_invalidates_on_pack_switch() {
        let mut images = Assets::<Image>::default();
        let mut materials = Assets::<StandardMaterial>::default();
        let mut cache = CardMaterialCache::default();

        let pack_a = sample_pack("pack-a", Some("#114422"), Some("#ffd580"));
        let png_bytes = valid_tiny_1x1_png();
        assert!(
            decode_pack_png(&png_bytes).is_some(),
            "synthetic 1x1 PNG must decode"
        );
        assert!(decode_pack_png(b"not a png").is_none());
        assert!(decode_pack_png(&[]).is_none());

        assert!(decode_pack_png(&png_bytes[..16]).is_none());

        let mut load_calls = 0usize;
        let (handle_1, hit_1) = cache.get_or_insert_material(
            Some(&pack_a),
            "rank_7",
            true,
            "7",
            None,
            "#00c6ff",
            &mut images,
            &mut materials,
            |pid, rel| {
                load_calls += 1;
                assert_eq!(pid, "pack-a");
                assert_eq!(rel, "cards/rank_7.png");
                Some(png_bytes.clone())
            },
        );
        assert!(!hit_1);
        assert_eq!(load_calls, 1);

        // Second lookup is a cache hit and does not re-read from disk.
        let (handle_2, hit_2) = cache.get_or_insert_material(
            Some(&pack_a),
            "rank_7",
            true,
            "7",
            None,
            "#00c6ff",
            &mut images,
            &mut materials,
            |_, _| {
                load_calls += 1;
                Some(png_bytes.clone())
            },
        );
        assert!(hit_2);
        assert_eq!(load_calls, 1);
        assert_eq!(handle_1, handle_2);

        // Invalid PNG bytes fall back gracefully to procedural material without panicking.
        let (fallback_handle, hit_fb) = cache.get_or_insert_material(
            Some(&pack_a),
            "back",
            false,
            "",
            None,
            "#2d3561",
            &mut images,
            &mut materials,
            |_, _| Some(b"corrupt-png-bytes".to_vec()),
        );
        assert!(!hit_fb);
        assert!(materials.get(&fallback_handle).is_some());
        assert_eq!(cache.len(), 2);

        // Switching active pack or bumping revision invalidates cached handles cleanly.
        assert!(cache.sync_active_pack(Some("pack-b"), 1));
        assert!(cache.is_empty());
        assert!(!cache.sync_active_pack(Some("pack-b"), 1));
        assert!(cache.sync_active_pack(Some("pack-b"), 2));
        assert!(!cache.sync_active_pack(Some("pack-b"), 2));
    }

    #[test]
    fn theme_hex_parsing_and_studio_theme_reset_work_cleanly() {
        assert_eq!(parse_hex_color("#0f0"), Some(Color::srgb_u8(0, 255, 0)));
        assert_eq!(
            parse_hex_color("#1a4d2e"),
            Some(Color::srgb_u8(0x1a, 0x4d, 0x2e))
        );
        assert_eq!(
            parse_hex_color("#ff8800cc"),
            Some(Color::srgba_u8(0xff, 0x88, 0x00, 0xcc))
        );
        assert_eq!(parse_hex_color("1a4d2e"), None);
        assert_eq!(parse_hex_color("#zzzzzz"), None);

        let pack = sample_pack("emerald", Some("#1a4d2e"), Some("#ffe099"));
        let resolved = resolve_studio_theme(Some(&pack));
        assert_eq!(resolved.table_felt, Color::srgb_u8(0x1a, 0x4d, 0x2e));
        assert_eq!(resolved.spotlight_tint, Color::srgb_u8(0xff, 0xe0, 0x99));

        let reset = resolve_studio_theme(None);
        assert_eq!(reset, ResolvedStudioTheme::default());
    }

    #[test]
    fn headless_minimal_plugins_app_syncs_scenes_and_theme_without_panic() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<LatestTvState>();
        app.init_resource::<StudioThemeState>();
        app.init_resource::<Assets<StandardMaterial>>();
        app.init_resource::<Assets<Image>>();
        app.init_resource::<CardMaterialCache>();
        app.add_systems(Update, (sync_studio_theme, sync_table_entities));

        let felt_mat = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: DEFAULT_TABLE_FELT_COLOR,
                ..default()
            });
        app.world_mut()
            .spawn((MeshMaterial3d(felt_mat.clone()), TableFeltMarker));
        app.world_mut().spawn((
            SpotLight {
                color: DEFAULT_SPOTLIGHT_COLOR,
                ..default()
            },
            ActiveSeatSpotlight {
                target_pos: Vec3::ZERO,
            },
        ));
        app.world_mut().spawn((
            DirectionalLight {
                color: DEFAULT_KEY_LIGHT_COLOR,
                ..default()
            },
            StudioKeyLight,
        ));

        let players = sample_players(8);
        let skyjo_scene = TableSceneSpec {
            game_id: "skyjo".into(),
            game_title: "Skyjo".into(),
            phase_label: "Playing".into(),
            banner_text: Some("FINAL ROUND".into()),
            banner_accent_hex: Some("#ff6b6b".into()),
            round_label: "Round 2".into(),
            deck_count: 60,
            deck_back_key: "back".into(),
            discard_top: Some(SceneCard::face_up("val_5", "5", None, "#22c55e", None)),
            discard_count: 8,
            center_cards: vec![SceneCard::face_up("val_n2", "-2", None, "#3b82f6", None)],
            seats: players
                .iter()
                .enumerate()
                .map(|(i, p)| SceneSeat {
                    player_id: p.id.clone(),
                    name: p.name.clone(),
                    avatar: p.avatar,
                    is_bot: p.is_bot,
                    connected: true,
                    is_active: i == 0,
                    is_highlighted: i == 3,
                    status_badge: (i == 3).then(|| "FIRST OUT".to_owned()),
                    score_label: format!("{} pts", i * 7),
                    layout: SeatCardLayout::Grid { cols: 4, rows: 3 },
                    cards: vec![SceneCard::face_down(Some(p.id.clone())); 12],
                })
                .collect(),
            standings: vec![SceneStanding {
                player_id: players[0].id.clone(),
                name: players[0].name.clone(),
                avatar: players[0].avatar,
                score: 0,
                delta_label: "+0".into(),
                badge: "LEAD".into(),
                is_winner: true,
            }],
            show_podium: false,
            can_next_round: false,
            match_over: false,
            rule_summary: "Target 100 pts".into(),
            ..TableSceneSpec::default()
        };

        let pack = sample_pack("forest", Some("#14532d"), Some("#fde68a"));
        app.world_mut()
            .resource_mut::<LatestTvState>()
            .apply_snapshot(base_snapshot(
                RoomStatus::Playing,
                players.clone(),
                Some(skyjo_scene),
                Some(pack),
            ));
        app.update();

        // 8 seats, 1 deck + 1 discard + 1 center card + 8*12 grid cards = 99 cards.
        assert_eq!(
            app.world_mut()
                .query::<&SeatAvatarEntity>()
                .iter(app.world())
                .count(),
            8
        );
        assert_eq!(
            app.world_mut()
                .query::<&TableCardEntity>()
                .iter(app.world())
                .count(),
            99
        );
        assert_eq!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(&felt_mat)
                .unwrap()
                .base_color,
            Color::srgb_u8(0x14, 0x53, 0x2d)
        );
        assert_eq!(
            app.world_mut()
                .query::<&SpotLight>()
                .single(app.world())
                .unwrap()
                .color,
            Color::srgb_u8(0xfd, 0xe6, 0x8a)
        );

        // Return to Lobby with no active pack -> theme resets to defaults and cards despawn cleanly.
        app.world_mut()
            .resource_mut::<LatestTvState>()
            .apply_snapshot(base_snapshot(
                RoomStatus::Lobby,
                players[..3].to_vec(),
                None,
                None,
            ));
        app.update();

        assert_eq!(
            app.world_mut()
                .query::<&SeatAvatarEntity>()
                .iter(app.world())
                .count(),
            3
        );
        assert_eq!(
            app.world_mut()
                .query::<&TableCardEntity>()
                .iter(app.world())
                .count(),
            0
        );
        assert_eq!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(&felt_mat)
                .unwrap()
                .base_color,
            parse_hex_color(crate::themes::GameStudioTheme::for_game(Some("skyjo")).felt_hex)
                .unwrap()
        );
        assert_eq!(
            app.world_mut()
                .query::<&SpotLight>()
                .single(app.world())
                .unwrap()
                .color,
            parse_hex_color(crate::themes::GameStudioTheme::for_game(Some("skyjo")).turn_ring_hex)
                .unwrap()
        );
    }
}
