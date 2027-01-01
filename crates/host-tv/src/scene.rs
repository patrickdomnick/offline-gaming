use crate::bridge::LatestTvState;
use crate::graphics::{GraphicsSettings, GraphicsTier, apply_camera_tier};
use bevy::image::{Image, ImageSampler};
use bevy::light::GlobalAmbientLight;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use game_cabo::{CaboPhase, CaboTvView};
use platform_core::{AvatarId, PlayerId, TvSnapshot};
use std::collections::{HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub const TABLE_SURFACE_Y: f32 = 0.65;
pub const TABLE_RADIUS: f32 = 3.35;
pub const AVATAR_RING_RADIUS: f32 = 4.35;
pub const CARD_WIDTH: f32 = 0.44;
pub const CARD_HEIGHT: f32 = 0.024;
pub const CARD_LENGTH: f32 = 0.64;

/// Logical ECS component representing a player seat totem around the studio table.
/// Always spawned in both 3D TV mode and headless `MinimalPlugins` tests.
#[derive(Component, Debug, Clone)]
pub struct SeatAvatarEntity {
    pub player_id: PlayerId,
    pub seat_index: usize,
    pub avatar_id: AvatarId,
    pub is_active: bool,
    pub called_cabo: bool,
    pub is_bot: bool,
    pub connected: bool,
    pub anchor_pos: Vec3,
}

/// Which zone a logical table card occupies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardZone {
    DrawDeck,
    DiscardPile,
    PlayerSlot {
        seat_index: usize,
        slot_index: usize,
    },
}

/// Logical ECS component representing a card stack or player slot card on the table.
/// Always spawned in both 3D TV mode and headless `MinimalPlugins` tests.
#[derive(Component, Debug, Clone)]
pub struct TableCardEntity {
    pub zone: CardZone,
    pub owner_id: Option<PlayerId>,
    pub face_up: bool,
    pub value: Option<u8>,
    pub target_pos: Vec3,
    pub target_rot: Quat,
    pub stack_count: usize,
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
    pub card_face_mats: [Handle<StandardMaterial>; 14],
    pub dark_chrome_mat: Handle<StandardMaterial>,
    pub bot_visor_mat: Handle<StandardMaterial>,
    pub halo_active_mat: Handle<StandardMaterial>,
    pub halo_idle_mat: Handle<StandardMaterial>,
    pub beacon_mat: Handle<StandardMaterial>,
}

/// Spawns the PlayLink game-show studio stage, lighting rig, camera, and procedural card textures.
pub fn setup_studio_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    graphics: Res<GraphicsSettings>,
) {
    commands.insert_resource(ClearColor(Color::srgb(0.035, 0.032, 0.088)));
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.55, 0.62, 0.95),
        brightness: 210.0,
        affects_lightmapped_meshes: true,
    });

    // Build shared reusable meshes and procedural textures.
    let pedestal_mesh = make_mesh(&mut meshes, Cylinder::new(0.46, 0.36));
    let pedestal_ring_mesh = make_mesh(&mut meshes, Torus::new(0.032, 0.45));
    let body_mesh = make_mesh(&mut meshes, Capsule3d::new(0.22, 0.48));
    let head_mesh = make_mesh(&mut meshes, Sphere::new(0.21));
    let bot_visor_mesh = make_mesh(&mut meshes, Cuboid::new(0.28, 0.09, 0.14));
    let halo_mesh = make_mesh(&mut meshes, Torus::new(0.035, 0.36));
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
    let card_back_image = images.add(build_card_back_image());
    let card_back_mat = materials.add(StandardMaterial {
        base_color_texture: Some(card_back_image),
        perceptual_roughness: 0.35,
        metallic: 0.18,
        ..default()
    });
    let unknown_img = images.add(build_card_face_image(None));
    let card_unknown_face_mat = materials.add(StandardMaterial {
        base_color_texture: Some(unknown_img),
        perceptual_roughness: 0.38,
        metallic: 0.05,
        ..default()
    });
    let card_face_mats: [Handle<StandardMaterial>; 14] = std::array::from_fn(|val| {
        let tex = images.add(build_card_face_image(Some(val as u8)));
        materials.add(StandardMaterial {
            base_color_texture: Some(tex),
            perceptual_roughness: 0.32,
            metallic: 0.04,
            ..default()
        })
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
        card_face_mats,
        dark_chrome_mat: dark_chrome_mat.clone(),
        bot_visor_mat,
        halo_active_mat,
        halo_idle_mat,
        beacon_mat,
    });

    // --- Circular multi-tiered PlayLink studio stage ---
    let outer_floor_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.06, 0.065, 0.145),
        metallic: 0.35,
        perceptual_roughness: 0.46,
        ..default()
    });
    let dais_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.09, 0.095, 0.22),
        metallic: 0.55,
        perceptual_roughness: 0.32,
        ..default()
    });
    let table_top_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.11, 0.10, 0.26),
        metallic: 0.15,
        perceptual_roughness: 0.58,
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
    let pillar_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.09, 0.19),
        metallic: 0.72,
        perceptual_roughness: 0.34,
        ..default()
    });

    // Outer floor disc
    spawn_static_mesh(
        &mut commands,
        make_mesh(&mut meshes, Cylinder::new(12.0, 0.16)),
        outer_floor_mat,
        Transform::from_xyz(0.0, -0.24, 0.0),
    );
    // Elevated mid studio dais
    spawn_static_mesh(
        &mut commands,
        make_mesh(&mut meshes, Cylinder::new(6.2, 0.18)),
        dais_mat,
        Transform::from_xyz(0.0, -0.09, 0.0),
    );
    // Glowing cyan outer neon ring
    spawn_static_mesh(
        &mut commands,
        make_mesh(&mut meshes, Torus::new(0.065, 6.22)),
        cyan_neon_mat.clone(),
        Transform::from_xyz(0.0, 0.01, 0.0),
    );
    // Secondary cyan inner floor ring
    spawn_static_mesh(
        &mut commands,
        make_mesh(&mut meshes, Torus::new(0.03, 4.88)),
        cyan_neon_mat.clone(),
        Transform::from_xyz(0.0, 0.01, 0.0),
    );
    // Table pedestal base
    spawn_static_mesh(
        &mut commands,
        make_mesh(&mut meshes, Cylinder::new(1.55, TABLE_SURFACE_Y - 0.1)),
        dark_chrome_mat,
        Transform::from_xyz(0.0, (TABLE_SURFACE_Y - 0.1) * 0.5, 0.0),
    );
    // Circular card table top
    spawn_static_mesh(
        &mut commands,
        make_mesh(&mut meshes, Cylinder::new(TABLE_RADIUS, 0.14)),
        table_top_mat,
        Transform::from_xyz(0.0, TABLE_SURFACE_Y - 0.07, 0.0),
    );
    // Inner glowing cyan center mat for deck & discard
    spawn_static_mesh(
        &mut commands,
        make_mesh(&mut meshes, Cylinder::new(1.18, 0.015)),
        center_well_mat,
        Transform::from_xyz(0.0, TABLE_SURFACE_Y + 0.002, 0.0),
    );
    spawn_static_mesh(
        &mut commands,
        make_mesh(&mut meshes, Torus::new(0.022, 1.19)),
        cyan_neon_mat,
        Transform::from_xyz(0.0, TABLE_SURFACE_Y + 0.01, 0.0),
    );
    // Glowing magenta outer table rim
    spawn_static_mesh(
        &mut commands,
        make_mesh(&mut meshes, Torus::new(0.06, TABLE_RADIUS + 0.02)),
        magenta_neon_mat.clone(),
        Transform::from_xyz(0.0, TABLE_SURFACE_Y, 0.0),
    );

    // Architectural studio perimeter pillars catching colored rim light.
    let pillar_mesh = make_mesh(&mut meshes, Cylinder::new(0.24, 6.4));
    let pillar_strip_mesh = make_mesh(&mut meshes, Cuboid::new(0.08, 4.8, 0.08));
    for i in 0..8 {
        let angle = (i as f32 / 8.0) * TAU + PI / 8.0;
        let r = 8.9;
        let x = angle.cos() * r;
        let z = angle.sin() * r;
        spawn_static_mesh(
            &mut commands,
            pillar_mesh.clone(),
            pillar_mat.clone(),
            Transform::from_xyz(x, 3.0, z),
        );
        let strip_mat = if i % 2 == 0 {
            magenta_neon_mat.clone()
        } else {
            // subtle reuse
            materials.add(StandardMaterial {
                base_color: Color::srgb(0.0, 0.9, 1.0),
                emissive: LinearRgba::new(0.0, 2.2, 3.4, 1.0),
                ..default()
            })
        };
        let inward_rot = Quat::from_rotation_y(-angle + FRAC_PI_2);
        spawn_static_mesh(
            &mut commands,
            pillar_strip_mesh.clone(),
            strip_mat,
            Transform::from_xyz(x * 0.96, 2.8, z * 0.96).with_rotation(inward_rot),
        );
    }

    // --- Broadcast Studio Lighting Rig ---
    let shadows_on = !matches!(
        graphics.active_tier,
        GraphicsTier::Low | GraphicsTier::SolariPathTracing
    );
    let contact_on = matches!(graphics.active_tier, GraphicsTier::High);

    commands.spawn((
        DirectionalLight {
            color: Color::srgb(1.0, 0.94, 0.86),
            illuminance: 6_800.0,
            shadow_maps_enabled: shadows_on,
            contact_shadows_enabled: contact_on,
            ..default()
        },
        Transform::from_xyz(4.5, 9.5, 5.2)
            .looking_at(Vec3::new(0.0, TABLE_SURFACE_Y, 0.0), Vec3::Y),
        StudioKeyLight,
    ));

    // Electric cyan rim light
    commands.spawn((
        PointLight {
            color: Color::srgb(0.12, 0.88, 1.0),
            intensity: 1_100_000.0,
            range: 22.0,
            shadow_maps_enabled: false,
            contact_shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(-6.4, 4.2, -3.5),
        StudioRimLight {
            base_intensity: 1_100_000.0,
        },
    ));

    // Vibrant magenta rim light
    commands.spawn((
        PointLight {
            color: Color::srgb(1.0, 0.25, 0.68),
            intensity: 950_000.0,
            range: 22.0,
            shadow_maps_enabled: false,
            contact_shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(6.4, 4.0, -3.0),
        StudioRimLight {
            base_intensity: 950_000.0,
        },
    ));

    // Dynamic overhead SpotLight tracking the active player's seat.
    commands.spawn((
        SpotLight {
            color: Color::srgb(1.0, 0.92, 0.72),
            intensity: 2_200_000.0,
            range: 18.0,
            inner_angle: 0.26,
            outer_angle: 0.56,
            shadow_maps_enabled: shadows_on,
            contact_shadows_enabled: contact_on,
            ..default()
        },
        Transform::from_xyz(0.0, 6.4, 0.0)
            .looking_at(Vec3::new(0.0, TABLE_SURFACE_Y, 0.0), Vec3::Z),
        ActiveSeatSpotlight {
            target_pos: Vec3::new(0.0, TABLE_SURFACE_Y, 0.0),
        },
    ));

    // --- Broadcast TV Camera ---
    let cam = commands
        .spawn((
            Camera3d::default(),
            Transform::from_xyz(0.0, 7.6, 8.9).looking_at(Vec3::new(0.0, 0.45, -0.35), Vec3::Y),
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

/// Applies live graphics tier changes (`F2` or adapter probe result) to camera and lights.
pub fn sync_graphics_tier(
    mut commands: Commands,
    mut graphics: ResMut<GraphicsSettings>,
    camera_q: Query<Entity, With<StudioCamera>>,
    mut key_light_q: Query<&mut DirectionalLight, With<StudioKeyLight>>,
    mut spot_q: Query<&mut SpotLight, With<ActiveSeatSpotlight>>,
    mut rim_q: Query<(&mut PointLight, &StudioRimLight)>,
) {
    if !graphics.dirty {
        return;
    }
    graphics.dirty = false;

    let tier = graphics.active_tier;
    let shadows_on = !matches!(tier, GraphicsTier::Low | GraphicsTier::SolariPathTracing);
    let contact_on = matches!(tier, GraphicsTier::High);

    for entity in &camera_q {
        apply_camera_tier(&mut commands, entity, tier, graphics.solari_available());
    }
    for mut key in &mut key_light_q {
        key.shadow_maps_enabled = shadows_on;
        key.contact_shadows_enabled = contact_on;
    }
    for mut spot in &mut spot_q {
        spot.shadow_maps_enabled = shadows_on;
        spot.contact_shadows_enabled = contact_on;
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

/// Synchronizes logical [`SeatAvatarEntity`] and [`TableCardEntity`] ECS entities from [`LatestTvState`].
/// Works with or without 3D rendering (`StudioAssets` is optional for headless/test execution).
#[allow(clippy::too_many_arguments)]
pub fn sync_table_entities(
    mut commands: Commands,
    tv_state: Res<LatestTvState>,
    studio_assets: Option<Res<StudioAssets>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut last_rev: Local<u64>,
    mut seats_q: Query<(Entity, &mut SeatAvatarEntity, Option<&Children>)>,
    mut cards_q: Query<(Entity, &mut TableCardEntity, Option<&Children>)>,
    body_marker_q: Query<&MeshMaterial3d<StandardMaterial>, With<AvatarBodyMarker>>,
    ring_marker_q: Query<&MeshMaterial3d<StandardMaterial>, With<AvatarPedestalRingMarker>>,
    halo_q: Query<Entity, With<AvatarHaloMarker>>,
    beacon_q: Query<Entity, With<AvatarBeaconMarker>>,
    face_cap_q: Query<Entity, With<CardFaceCapMarker>>,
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

    let desired_seats = build_desired_seats(snapshot, tv_state.cabo_view.as_ref());
    let desired_cards = build_desired_cards(tv_state.cabo_view.as_ref());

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
                let avatar_changed =
                    seat.avatar_id != desired.avatar_id || seat.connected != desired.connected;
                *seat = desired.clone();

                if let (Some(assets), Some(mats), Some(children)) =
                    (studio_assets.as_deref(), materials.as_deref_mut(), children)
                {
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
            let yaw = desired.anchor_pos.x.atan2(desired.anchor_pos.z) + PI;
            let tf = Transform::from_translation(desired.anchor_pos)
                .with_rotation(Quat::from_rotation_y(yaw));
            let entity = commands
                .spawn((desired.clone(), tf, Visibility::default()))
                .id();

            if let (Some(assets), Some(mats)) = (studio_assets.as_deref(), materials.as_deref_mut())
            {
                attach_seat_visuals(&mut commands, entity, desired, assets, mats);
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
                let value_changed = card.value != desired.value || card.face_up != desired.face_up;
                *card = desired.clone();

                if value_changed
                    && let (Some(assets), Some(children)) = (studio_assets.as_deref(), children)
                {
                    let face_mat = card_face_material(assets, desired.value);
                    for child in children.iter() {
                        if face_cap_q.contains(child) {
                            commands
                                .entity(child)
                                .insert(MeshMaterial3d(face_mat.clone()));
                        }
                    }
                }
            }
        } else {
            let tf =
                Transform::from_translation(desired.target_pos).with_rotation(desired.target_rot);
            let entity = commands
                .spawn((desired.clone(), tf, Visibility::default()))
                .id();

            if let Some(assets) = studio_assets.as_deref() {
                attach_card_visuals(&mut commands, entity, desired, assets);
            }
        }
    }

    for (entity, card, _) in &cards_q {
        if !seen_cards.contains(&card.zone) {
            commands.entity(entity).despawn();
        }
    }
}

type SlabFilter = (
    With<CardVisualSlabMarker>,
    Without<TableCardEntity>,
    Without<SeatAvatarEntity>,
);
type SpotlightFilter = (Without<SeatAvatarEntity>, Without<TableCardEntity>);

/// Smoothly animates cards (slide + flip), avatar idle bounce, CABO beacon pulse, and spotlight sweep.
pub fn animate_studio_entities(
    time: Res<Time>,
    tv_state: Res<LatestTvState>,
    mut cards_q: Query<
        (&TableCardEntity, &mut Transform, Option<&Children>),
        Without<SeatAvatarEntity>,
    >,
    mut slab_q: Query<&mut Transform, SlabFilter>,
    mut seats_q: Query<(&SeatAvatarEntity, &mut Transform), Without<TableCardEntity>>,
    mut spotlight_q: Query<(&ActiveSeatSpotlight, &mut Transform, &mut SpotLight), SpotlightFilter>,
) {
    let dt = time.delta_secs().min(0.05);
    let lerp_t = 1.0 - (-10.0 * dt).exp();
    let elapsed = time.elapsed_secs();

    for (card, mut tf, children) in &mut cards_q {
        tf.translation = tf.translation.lerp(card.target_pos, lerp_t);
        tf.rotation = tf.rotation.slerp(card.target_rot, lerp_t);

        if card.zone == CardZone::DrawDeck
            && let Some(children) = children
        {
            let stack_scale = (card.stack_count as f32 / 14.0).clamp(0.4, 3.8);
            for child in children.iter() {
                if let Ok(mut slab_tf) = slab_q.get_mut(child) {
                    slab_tf.scale.y = slab_tf.scale.y + (stack_scale - slab_tf.scale.y) * lerp_t;
                }
            }
        }
    }

    for (seat, mut tf) in &mut seats_q {
        let phase = seat.seat_index as f32 * 0.9;
        let bob = if seat.is_active {
            (elapsed * 4.5 + phase).sin().abs() * 0.11
        } else {
            (elapsed * 1.6 + phase).sin() * 0.025
        };
        let desired_pos = seat.anchor_pos + Vec3::Y * bob;
        tf.translation = tf.translation.lerp(desired_pos, lerp_t);

        let yaw = seat.anchor_pos.x.atan2(seat.anchor_pos.z) + PI;
        let desired_rot = Quat::from_rotation_y(yaw);
        tf.rotation = tf.rotation.slerp(desired_rot, lerp_t);
    }

    let cabo_called = tv_state
        .cabo_view
        .as_ref()
        .is_some_and(|v| v.cabo_caller_id.is_some());

    for (spot, mut tf, mut light) in &mut spotlight_q {
        let desired_pos = Vec3::new(spot.target_pos.x * 0.4, 6.4, spot.target_pos.z * 0.4);
        tf.translation = tf.translation.lerp(desired_pos, 1.0 - (-5.0 * dt).exp());
        let look = Transform::from_translation(tf.translation).looking_at(spot.target_pos, Vec3::Z);
        tf.rotation = tf.rotation.slerp(look.rotation, 1.0 - (-6.0 * dt).exp());

        if cabo_called {
            let pulse = (elapsed * 6.0).sin() * 0.5 + 0.5;
            light.color = Color::srgb(1.0, 0.35 + pulse * 0.38, 0.25);
        } else {
            light.color = Color::srgb(1.0, 0.92, 0.72);
        }
    }
}

fn build_desired_seats(
    snapshot: &TvSnapshot,
    cabo_view: Option<&CaboTvView>,
) -> Vec<SeatAvatarEntity> {
    let conn_map: HashMap<&PlayerId, bool> = snapshot
        .room
        .players
        .iter()
        .map(|p| (&p.id, p.connected))
        .collect();

    if let Some(view) = cabo_view {
        let count = view.players.len().max(1);
        let in_playing = matches!(view.phase, CaboPhase::Playing);
        view.players
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let angle = seat_angle(idx, count);
                let anchor_pos = Vec3::new(
                    angle.sin() * AVATAR_RING_RADIUS,
                    0.0,
                    angle.cos() * AVATAR_RING_RADIUS,
                );
                SeatAvatarEntity {
                    player_id: p.id.clone(),
                    seat_index: idx,
                    avatar_id: p.avatar,
                    is_active: in_playing && p.id == view.active_player_id,
                    called_cabo: p.called_cabo,
                    is_bot: p.is_bot,
                    connected: conn_map.get(&p.id).copied().unwrap_or(true),
                    anchor_pos,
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
                let angle = seat_angle(idx, count);
                let anchor_pos = Vec3::new(
                    angle.sin() * AVATAR_RING_RADIUS,
                    0.0,
                    angle.cos() * AVATAR_RING_RADIUS,
                );
                SeatAvatarEntity {
                    player_id: p.id.clone(),
                    seat_index: idx,
                    avatar_id: p.avatar,
                    is_active: p.is_host,
                    called_cabo: false,
                    is_bot: p.is_bot,
                    connected: p.connected,
                    anchor_pos,
                }
            })
            .collect()
    }
}

fn build_desired_cards(cabo_view: Option<&CaboTvView>) -> Vec<TableCardEntity> {
    let Some(view) = cabo_view else {
        return Vec::new();
    };

    let mut cards = Vec::new();

    if view.deck_count > 0 {
        let stack_lift = (view.deck_count as f32 * 0.0022).min(0.10);
        cards.push(TableCardEntity {
            zone: CardZone::DrawDeck,
            owner_id: None,
            face_up: false,
            value: None,
            target_pos: Vec3::new(-0.46, TABLE_SURFACE_Y + 0.025 + stack_lift * 0.5, 0.0),
            target_rot: Quat::from_rotation_z(PI),
            stack_count: view.deck_count,
        });
    }

    if view.discard_count > 0 {
        cards.push(TableCardEntity {
            zone: CardZone::DiscardPile,
            owner_id: None,
            face_up: true,
            value: view.discard_top,
            target_pos: Vec3::new(0.46, TABLE_SURFACE_Y + 0.032, 0.0),
            target_rot: Quat::from_rotation_y(-0.08),
            stack_count: view.discard_count,
        });
    }

    let count = view.players.len().max(1);
    for (seat_index, player) in view.players.iter().enumerate() {
        let angle = seat_angle(seat_index, count);
        let dir = Vec3::new(angle.sin(), 0.0, angle.cos());
        let tangent = Vec3::new(angle.cos(), 0.0, -angle.sin());
        let yaw = angle + PI;

        let n_cards = player.cards.len();
        for (slot_index, slot) in player.cards.iter().enumerate() {
            // Arrange slots in a clean 2-column grid (classic CABO 2x2) or row if > 4.
            let (col_offset, row_offset) = if n_cards <= 4 {
                let col = (slot_index % 2) as f32 - 0.5;
                let row = (slot_index / 2) as f32 - 0.5;
                (col * 0.54, row * 0.72)
            } else {
                let spread = slot_index as f32 - (n_cards as f32 - 1.0) * 0.5;
                (spread * 0.48, 0.0)
            };

            let base_radius = 2.25;
            let pos = dir * (base_radius + row_offset)
                + tangent * col_offset
                + Vec3::Y * (TABLE_SURFACE_Y + 0.022 + if slot.face_up { 0.02 } else { 0.0 });
            let flip = if slot.face_up {
                Quat::IDENTITY
            } else {
                Quat::from_rotation_z(PI)
            };
            let rot = Quat::from_rotation_y(yaw) * flip;

            cards.push(TableCardEntity {
                zone: CardZone::PlayerSlot {
                    seat_index,
                    slot_index,
                },
                owner_id: Some(player.id.clone()),
                face_up: slot.face_up,
                value: slot.value,
                target_pos: pos,
                target_rot: rot,
                stack_count: 1,
            });
        }
    }

    cards
}

/// Distributes player seats around the circular studio table facing the center (away from TV camera back arc).
fn seat_angle(seat_index: usize, total: usize) -> f32 {
    if total == 1 {
        return 0.0;
    }
    if total == 2 {
        return if seat_index == 0 {
            -FRAC_PI_2
        } else {
            FRAC_PI_2
        };
    }
    // Slight arc offset so seats frame symmetrically around the TV broadcast camera.
    let step = TAU / total as f32;
    PI + step * (seat_index as f32) + step * 0.5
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

fn attach_seat_visuals(
    commands: &mut Commands,
    parent: Entity,
    seat: &SeatAvatarEntity,
    assets: &StudioAssets,
    materials: &mut Assets<StandardMaterial>,
) {
    let base_col = avatar_color(seat.avatar_id, seat.connected);
    let body_mat = materials.add(StandardMaterial {
        base_color: base_col,
        metallic: 0.22,
        perceptual_roughness: 0.28,
        ..default()
    });
    let ring_mat = materials.add(StandardMaterial {
        base_color: base_col,
        emissive: avatar_emissive(seat.avatar_id, seat.is_active, seat.connected),
        perceptual_roughness: 0.2,
        ..default()
    });

    let halo_vis = if seat.is_active {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    let beacon_vis = if seat.called_cabo {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };

    commands.entity(parent).with_children(|p| {
        spawn_child_mesh(
            p,
            assets.pedestal_mesh.clone(),
            assets.dark_chrome_mat.clone(),
            Transform::from_xyz(0.0, 0.18, 0.0),
            (),
        );
        spawn_child_mesh(
            p,
            assets.pedestal_ring_mesh.clone(),
            ring_mat,
            Transform::from_xyz(0.0, 0.36, 0.0),
            AvatarPedestalRingMarker,
        );
        spawn_child_mesh(
            p,
            assets.body_mesh.clone(),
            body_mat.clone(),
            Transform::from_xyz(0.0, 0.84, 0.0),
            AvatarBodyMarker,
        );
        spawn_child_mesh(
            p,
            assets.head_mesh.clone(),
            body_mat,
            Transform::from_xyz(0.0, 1.44, 0.0),
            AvatarBodyMarker,
        );
        if seat.is_bot {
            spawn_child_mesh(
                p,
                assets.bot_visor_mesh.clone(),
                assets.bot_visor_mat.clone(),
                Transform::from_xyz(0.0, 1.45, 0.16),
                (),
            );
        }
        p.spawn((
            Mesh3d(assets.halo_mesh.clone()),
            MeshMaterial3d(assets.halo_active_mat.clone()),
            Transform::from_xyz(0.0, 1.78, 0.0),
            halo_vis,
            AvatarHaloMarker,
        ));
        p.spawn((
            Mesh3d(assets.beacon_mesh.clone()),
            MeshMaterial3d(assets.beacon_mat.clone()),
            Transform::from_xyz(0.0, 2.02, 0.0),
            beacon_vis,
            AvatarBeaconMarker,
        ));
    });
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
            commands.entity(child).insert(if seat.called_cabo {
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
    card: &TableCardEntity,
    assets: &StudioAssets,
) {
    let face_mat = card_face_material(assets, card.value);
    commands.entity(parent).with_children(|p| {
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
        // Patterned card back on -Y
        spawn_child_mesh(
            p,
            assets.card_cap_mesh.clone(),
            assets.card_back_mat.clone(),
            Transform::from_xyz(0.0, -(CARD_HEIGHT * 0.5 + 0.002), 0.0)
                .with_rotation(Quat::from_rotation_z(PI)),
            (),
        );
    });
}

fn card_face_material(assets: &StudioAssets, value: Option<u8>) -> Handle<StandardMaterial> {
    match value {
        Some(v) if (v as usize) < assets.card_face_mats.len() => {
            assets.card_face_mats[v as usize].clone()
        }
        _ => assets.card_unknown_face_mat.clone(),
    }
}

fn make_mesh(meshes: &mut Assets<Mesh>, shape: impl Meshable) -> Handle<Mesh> {
    let mesh = shape.mesh().build();
    #[cfg(feature = "solari")]
    let mesh = {
        let mut m = mesh;
        let _ = m.generate_tangents();
        m.enable_raytracing = true;
        m
    };
    meshes.add(mesh)
}

fn spawn_static_mesh(
    commands: &mut Commands,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    transform: Transform,
) {
    let entity = commands
        .spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material), transform))
        .id();
    #[cfg(feature = "solari")]
    commands
        .entity(entity)
        .insert(bevy::solari::prelude::RaytracingMesh3d(mesh));
    #[cfg(not(feature = "solari"))]
    let _ = entity;
}

fn spawn_child_mesh(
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

/// Generates a vibrant diamond-grid card back texture for face-down CABO cards.
fn build_card_back_image() -> Image {
    let w = 64u32;
    let h = 96u32;
    let mut pixels = vec![0u8; (w * h * 4) as usize];

    for y in 0..h {
        for x in 0..w {
            let border = x < 5 || x >= w - 5 || y < 5 || y >= h - 5;
            let inner_border = x == 7 || x == w - 8 || y == 7 || y == h - 8;
            let cx = (x as i32 - (w as i32 / 2)).abs();
            let cy = (y as i32 - (h as i32 / 2)).abs();
            let diamond =
                ((x as i32 + y as i32) % 12 == 0) || ((x as i32 - y as i32).rem_euclid(12) == 0);
            let emblem = cx * 3 + cy * 2 < 36 && cx * 3 + cy * 2 > 22;

            let col: [u8; 4] = if border {
                [240, 245, 255, 255]
            } else if inner_border || emblem {
                [0, 212, 255, 255]
            } else if diamond {
                [155, 72, 235, 255]
            } else {
                [38, 28, 92, 255]
            };

            let idx = ((y * w + x) as usize) * 4;
            pixels[idx..idx + 4].copy_from_slice(&col);
        }
    }

    let mut img = Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    );
    img.sampler = ImageSampler::linear();
    img
}

/// Generates a high-contrast color-coded card face texture with crisp centered digits (`0..=13`).
fn build_card_face_image(value: Option<u8>) -> Image {
    let w = 64u32;
    let h = 96u32;
    let mut pixels = vec![0u8; (w * h * 4) as usize];

    let accent: [u8; 3] = match value {
        Some(0) => [255, 204, 48],       // Gold
        Some(1..=3) => [46, 229, 157],   // Mint
        Some(4..=6) => [0, 198, 255],    // Sky cyan
        Some(7 | 8) => [72, 130, 255],   // Peek Own
        Some(9 | 10) => [170, 96, 255],  // Spy Other
        Some(11 | 12) => [255, 84, 168], // Swap
        Some(13) => [255, 78, 72],       // King
        _ => [120, 132, 165],
    };

    for y in 0..h {
        for x in 0..w {
            let outer = x < 4 || x >= w - 4 || y < 4 || y >= h - 4;
            let stripe = (10..16).contains(&y) && (10..w - 10).contains(&x)
                || (h - 16..h - 10).contains(&y) && (10..w - 10).contains(&x);
            let col: [u8; 4] = if outer || stripe {
                [accent[0], accent[1], accent[2], 255]
            } else {
                [248, 249, 255, 255]
            };
            let idx = ((y * w + x) as usize) * 4;
            pixels[idx..idx + 4].copy_from_slice(&col);
        }
    }

    let label = match value {
        Some(v) => v.to_string(),
        None => "?".to_owned(),
    };
    draw_centered_bitmap_text(&mut pixels, w, h, &label, 5, [18, 20, 42, 255]);

    let mut img = Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    );
    img.sampler = ImageSampler::nearest();
    img
}

fn draw_centered_bitmap_text(
    pixels: &mut [u8],
    img_w: u32,
    img_h: u32,
    text: &str,
    scale: u32,
    color: [u8; 4],
) {
    let char_w = 3u32;
    let char_h = 5u32;
    let spacing = 1u32;
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return;
    }
    let total_w = (chars.len() as u32 * char_w + (chars.len() as u32 - 1) * spacing) * scale;
    let total_h = char_h * scale;
    let start_x = img_w.saturating_sub(total_w) / 2;
    let start_y = img_h.saturating_sub(total_h) / 2;

    for (ci, ch) in chars.iter().enumerate() {
        let glyph = bitmap_glyph_3x5(*ch);
        let ox = start_x + (ci as u32) * (char_w + spacing) * scale;
        for (row_i, row_bits) in glyph.iter().enumerate() {
            for col_i in 0..3u32 {
                if (row_bits >> (2 - col_i)) & 1 == 0 {
                    continue;
                }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = ox + col_i * scale + dx;
                        let py = start_y + row_i as u32 * scale + dy;
                        if px < img_w && py < img_h {
                            let idx = ((py * img_w + px) as usize) * 4;
                            pixels[idx..idx + 4].copy_from_slice(&color);
                        }
                    }
                }
            }
        }
    }
}

fn bitmap_glyph_3x5(ch: char) -> [u8; 5] {
    match ch {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        _ => [0b111, 0b001, 0b010, 0b000, 0b010],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_cabo::{
        CaboRules, PlayerRoundResult, PlayerTableView, RoundSummary, TurnStage, VisibleCardSlot,
    };
    use platform_core::{PlayerInfo, PlayerRole, RoomCode, RoomSnapshot, RoomStatus};
    use std::collections::BTreeMap;

    fn sample_players(n: usize) -> Vec<PlayerInfo> {
        (0..n)
            .map(|i| PlayerInfo {
                id: PlayerId(format!("p{i}")),
                name: format!("Player {}", i + 1),
                avatar: AvatarId(i as u8),
                is_host: i == 0,
                is_bot: i > 0,
                connected: true,
                role: PlayerRole::Player,
            })
            .collect()
    }

    fn base_snapshot(
        status: RoomStatus,
        players: Vec<PlayerInfo>,
        view: Option<CaboTvView>,
    ) -> TvSnapshot {
        TvSnapshot {
            host_urls: vec!["http://192.168.1.10:8080".into()],
            mdns_url: Some("http://play.local:8080".into()),
            primary_join_url: "http://192.168.1.10:8080".into(),
            qr_svg: String::new(),
            room: RoomSnapshot {
                room_code: RoomCode("CABO".into()),
                status,
                selected_game_id: game_cabo::GAME_ID.into(),
                active_rules: BTreeMap::new(),
                active_preset_id: Some("official-2nd-ed".into()),
                players,
                spectators: Vec::new(),
            },
            game_catalog: Vec::new(),
            presets: Vec::new(),
            active_game_view: view.map(|v| serde_json::to_value(v).expect("serialize view")),
            recent_events: Vec::new(),
        }
    }

    fn sample_cabo_view(phase: CaboPhase, players: &[PlayerInfo], face_up: bool) -> CaboTvView {
        CaboTvView {
            phase,
            round_number: 1,
            rules: CaboRules::default(),
            deck_count: 42,
            discard_top: Some(7),
            discard_count: 2,
            active_player_id: players[0].id.clone(),
            turn_stage: TurnStage::ChooseAction,
            cabo_caller_id: if matches!(phase, CaboPhase::Playing) {
                Some(players[1].id.clone())
            } else {
                None
            },
            turns_remaining_after_cabo: None,
            active_has_drawn_card: false,
            drawn_from_discard: false,
            drawn_discard_card: None,
            pending_ability: None,
            players: players
                .iter()
                .enumerate()
                .map(|(idx, p)| PlayerTableView {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    avatar: p.avatar,
                    is_bot: p.is_bot,
                    cards: vec![
                        VisibleCardSlot {
                            face_up,
                            value: face_up.then_some((idx * 2) as u8),
                        };
                        4
                    ],
                    total_score: (idx as u16) * 10,
                    last_round_score: (idx as u16) * 5,
                    resets_used: 0,
                    called_cabo: idx == 1 && matches!(phase, CaboPhase::Playing),
                    initial_peeks_done: 2,
                    initial_ready: true,
                })
                .collect(),
            last_round_summary: matches!(phase, CaboPhase::RoundEnd | CaboPhase::GameOver).then(
                || RoundSummary {
                    round_number: 1,
                    cabo_caller: Some(players[0].id.clone()),
                    cabo_success: Some(true),
                    kamikaze_player: None,
                    deck_depleted: false,
                    player_results: players
                        .iter()
                        .enumerate()
                        .map(|(idx, p)| PlayerRoundResult {
                            player_id: p.id.clone(),
                            name: p.name.clone(),
                            cards: vec![1, 2, 3, 4],
                            raw_sum: 10,
                            round_delta: 10,
                            reset_triggered: false,
                            new_total: (idx as u16 + 1) * 10,
                            is_winner: idx == 0,
                        })
                        .collect(),
                },
            ),
            winner_ids: if matches!(phase, CaboPhase::GameOver) {
                vec![players[0].id.clone()]
            } else {
                Vec::new()
            },
        }
    }

    #[test]
    fn headless_ecs_spawns_updates_and_despawns_table_entities_across_phases() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<LatestTvState>();
        app.add_systems(Update, sync_table_entities);

        let players = sample_players(3);

        // 1. Lobby: 3 seat avatars, 0 cards.
        app.world_mut()
            .resource_mut::<LatestTvState>()
            .apply_snapshot(base_snapshot(RoomStatus::Lobby, players.clone(), None));
        app.update();

        let seats = app
            .world_mut()
            .query::<&SeatAvatarEntity>()
            .iter(app.world())
            .count();
        let cards = app
            .world_mut()
            .query::<&TableCardEntity>()
            .iter(app.world())
            .count();
        assert_eq!(seats, 3);
        assert_eq!(cards, 0);

        // 2. InitialPeek: 3 seats, 1 deck + 1 discard + 3*4 player cards = 14 cards (all player cards face down).
        app.world_mut()
            .resource_mut::<LatestTvState>()
            .apply_snapshot(base_snapshot(
                RoomStatus::Playing,
                players.clone(),
                Some(sample_cabo_view(CaboPhase::InitialPeek, &players, false)),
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
            14
        );
        assert!(
            app.world_mut()
                .query::<&TableCardEntity>()
                .iter(app.world())
                .filter(|c| matches!(c.zone, CardZone::PlayerSlot { .. }))
                .all(|c| !c.face_up && c.value.is_none())
        );

        // 3. Playing (with CABO called on seat 1).
        app.world_mut()
            .resource_mut::<LatestTvState>()
            .apply_snapshot(base_snapshot(
                RoomStatus::Playing,
                players.clone(),
                Some(sample_cabo_view(CaboPhase::Playing, &players, false)),
            ));
        app.update();

        let cabo_seats = app
            .world_mut()
            .query::<&SeatAvatarEntity>()
            .iter(app.world())
            .filter(|s| s.called_cabo)
            .count();
        assert_eq!(cabo_seats, 1);

        // 4. RoundEnd: cards flip face up.
        app.world_mut()
            .resource_mut::<LatestTvState>()
            .apply_snapshot(base_snapshot(
                RoomStatus::Playing,
                players.clone(),
                Some(sample_cabo_view(CaboPhase::RoundEnd, &players, true)),
            ));
        app.update();

        assert_eq!(
            app.world_mut()
                .query::<&TableCardEntity>()
                .iter(app.world())
                .count(),
            14
        );
        assert!(
            app.world_mut()
                .query::<&TableCardEntity>()
                .iter(app.world())
                .filter(|c| matches!(c.zone, CardZone::PlayerSlot { .. }))
                .all(|c| c.face_up && c.value.is_some())
        );

        // 5. GameOver -> still 3 seats, 14 cards face up.
        app.world_mut()
            .resource_mut::<LatestTvState>()
            .apply_snapshot(base_snapshot(
                RoomStatus::GameOver,
                players.clone(),
                Some(sample_cabo_view(CaboPhase::GameOver, &players, true)),
            ));
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&TableCardEntity>()
                .iter(app.world())
                .count(),
            14
        );

        // 6. Return to Lobby with 2 players: excess seat and all cards despawn cleanly.
        let two_players = players[..2].to_vec();
        app.world_mut()
            .resource_mut::<LatestTvState>()
            .apply_snapshot(base_snapshot(RoomStatus::Lobby, two_players, None));
        app.update();

        assert_eq!(
            app.world_mut()
                .query::<&SeatAvatarEntity>()
                .iter(app.world())
                .count(),
            2
        );
        assert_eq!(
            app.world_mut()
                .query::<&TableCardEntity>()
                .iter(app.world())
                .count(),
            0
        );
    }
}
