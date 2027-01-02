//! True-to-phone customized 3D PlayLink figurines and cached HUD portrait thumbnails.

use crate::bridge::ServerBridge;
use crate::scene::{
    AvatarBeaconMarker, AvatarBodyMarker, AvatarHaloMarker, AvatarPedestalRingMarker,
    SeatAvatarEntity, StudioAssets, make_built_mesh, make_mesh, parse_hex_color, spawn_child_mesh,
};
use crate::textures::{
    build_avatar_face_image, build_avatar_hud_portrait_image, decode_avatar_image,
};
use bevy::prelude::*;
use platform_core::{PlayerAvatar, PlayerId};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};

/// Marker on a 3D avatar's stylized hands so active turns lean & gesture expressively.
#[derive(Component, Debug, Clone, Copy)]
pub struct AvatarHandMarker {
    pub side: f32,
    pub base_pos: Vec3,
}

/// Marker on a player's colored table mat / coaster resting in front of their seat.
#[derive(Component, Debug, Clone)]
pub struct SeatMatEntity {
    pub player_id: PlayerId,
}

/// Caches HUD portrait thumbnail `Image` handles per player, refreshing whenever profile or photo URL changes.
#[derive(Resource, Default)]
pub struct AvatarPortraitCache {
    entries: HashMap<PlayerId, (String, Handle<Image>)>,
}

impl AvatarPortraitCache {
    pub fn get_or_build(
        &mut self,
        player_id: &PlayerId,
        profile: &PlayerAvatar,
        bridge: Option<&ServerBridge>,
        images: &mut Assets<Image>,
    ) -> Handle<Image> {
        let fingerprint = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}",
            profile.head_shape,
            profile.base_color,
            profile.body_color,
            profile.head_color,
            profile.hat,
            profile.eyes,
            profile.glasses,
            profile.hair,
            profile.photo_url.as_deref().unwrap_or("")
        );
        if let Some((cached_fp, handle)) = self.entries.get(player_id)
            && *cached_fp == fingerprint
        {
            return handle.clone();
        }

        let img = profile
            .photo_url
            .as_ref()
            .and_then(|_| bridge.and_then(|b| b.read_avatar_photo(player_id)))
            .and_then(|(bytes, _)| decode_avatar_image(&bytes))
            .unwrap_or_else(|| build_avatar_hud_portrait_image(profile));
        let handle = images.add(img);
        self.entries
            .insert(player_id.clone(), (fingerprint, handle.clone()));
        handle
    }
}

fn tinted_color(hex: &str, fallback: Color, connected: bool) -> Color {
    let c = parse_hex_color(hex).unwrap_or(fallback).to_srgba();
    let dim = if connected { 1.0 } else { 0.38 };
    Color::srgb(c.red * dim, c.green * dim, c.blue * dim)
}

fn emissive_for(hex: &str, active: bool, connected: bool) -> LinearRgba {
    let c = parse_hex_color(hex)
        .unwrap_or(Color::srgb(0.0, 0.84, 1.0))
        .to_srgba();
    let gain = if !connected {
        0.04
    } else if active {
        3.0
    } else {
        0.9
    };
    LinearRgba::new(c.red * gain, c.green * gain, c.blue * gain, 1.0)
}

/// Spawns a full customized 3D figurine matching the player's phone avatar profile
/// (head shape, base/body/head colors, eyes/selfie faceplate, hair, hat, glasses, and hands).
#[allow(clippy::too_many_arguments)]
pub fn attach_custom_seat_visuals(
    commands: &mut Commands,
    parent: Entity,
    seat: &SeatAvatarEntity,
    assets: &StudioAssets,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    bridge: Option<&ServerBridge>,
) {
    let p = &seat.avatar_profile;
    let fallback_rgb = seat.avatar_id.clamped().rgb;
    let fallback_col = Color::srgb_u8(fallback_rgb[0], fallback_rgb[1], fallback_rgb[2]);

    let base_col = tinted_color(&p.base_color, fallback_col, seat.connected);
    let body_col = tinted_color(&p.body_color, fallback_col, seat.connected);
    let head_col = tinted_color(&p.head_color, Color::srgb(1.0, 0.84, 0.69), seat.connected);
    let hair_col = if seat.connected {
        Color::srgb(0.16, 0.12, 0.11)
    } else {
        Color::srgb(0.08, 0.08, 0.09)
    };
    let gold_col = Color::srgb(1.0, 0.82, 0.28);

    let ring_mat = materials.add(StandardMaterial {
        base_color: base_col,
        emissive: emissive_for(&p.base_color, seat.is_active, seat.connected),
        perceptual_roughness: 0.22,
        ..default()
    });
    let body_mat = materials.add(StandardMaterial {
        base_color: body_col,
        metallic: 0.18,
        perceptual_roughness: 0.34,
        ..default()
    });
    let head_mat = materials.add(StandardMaterial {
        base_color: head_col,
        metallic: 0.05,
        perceptual_roughness: 0.42,
        ..default()
    });
    let hair_mat = materials.add(StandardMaterial {
        base_color: hair_col,
        metallic: 0.08,
        perceptual_roughness: 0.56,
        ..default()
    });
    let hat_accent_mat = materials.add(StandardMaterial {
        base_color: base_col,
        metallic: 0.24,
        perceptual_roughness: 0.32,
        ..default()
    });
    let gold_mat = materials.add(StandardMaterial {
        base_color: gold_col,
        metallic: 0.90,
        perceptual_roughness: 0.18,
        emissive: LinearRgba::new(0.45, 0.34, 0.05, 1.0),
        ..default()
    });
    let dark_gloss_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.07, 0.08, 0.12),
        metallic: 0.55,
        perceptual_roughness: 0.14,
        ..default()
    });

    // Resolve faceplate texture (uploaded selfie photo if available, else procedural matching eyes).
    let face_img = p
        .photo_url
        .as_ref()
        .and_then(|_| bridge.and_then(|b| b.read_avatar_photo(&seat.player_id)))
        .and_then(|(bytes, _)| decode_avatar_image(&bytes))
        .unwrap_or_else(|| build_avatar_face_image(p));
    let face_img_handle = images.add(face_img);
    let face_mat = materials.add(StandardMaterial {
        base_color_texture: Some(face_img_handle),
        perceptual_roughness: 0.44,
        metallic: 0.02,
        ..default()
    });

    // Head geometry matching `profile.head_shape` (0..5).
    let (head_mesh, head_scale, face_z_offset) = match p.head_shape % 6 {
        1 => (
            make_mesh(meshes, Sphere::new(0.22)),
            Vec3::new(0.92, 1.18, 0.95),
            0.215,
        ),
        2 => (
            make_mesh(meshes, Cuboid::new(0.40, 0.40, 0.38)),
            Vec3::ONE,
            0.195,
        ),
        3 => (
            make_built_mesh(
                meshes,
                Cylinder::new(0.23, 0.40).mesh().resolution(6).build(),
            ),
            Vec3::ONE,
            0.205,
        ),
        4 => (make_mesh(meshes, Sphere::new(0.22)), Vec3::ONE, 0.225),
        5 => (
            make_mesh(meshes, Capsule3d::new(0.18, 0.18)),
            Vec3::new(1.0, 1.0, 0.95),
            0.185,
        ),
        _ => (assets.head_mesh.clone(), Vec3::splat(1.12), 0.228),
    };

    let halo_vis = if seat.is_active {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    let beacon_vis = if seat.is_highlighted {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    let head_y = 1.46_f32;

    commands.entity(parent).with_children(|ch| {
        // Pedestal + glowing base ring.
        spawn_child_mesh(
            ch,
            assets.pedestal_mesh.clone(),
            assets.dark_chrome_mat.clone(),
            Transform::from_xyz(0.0, 0.18, 0.0),
            (),
        );
        spawn_child_mesh(
            ch,
            assets.pedestal_ring_mesh.clone(),
            ring_mat,
            Transform::from_xyz(0.0, 0.36, 0.0),
            AvatarPedestalRingMarker,
        );

        // Torso + collar.
        spawn_child_mesh(
            ch,
            assets.body_mesh.clone(),
            body_mat,
            Transform::from_xyz(0.0, 0.85, 0.0).with_scale(Vec3::new(1.08, 1.0, 0.96)),
            AvatarBodyMarker,
        );
        spawn_child_mesh(
            ch,
            assets.pedestal_ring_mesh.clone(),
            hat_accent_mat.clone(),
            Transform::from_xyz(0.0, 1.19, 0.0).with_scale(Vec3::splat(0.46)),
            (),
        );

        // Expressive hands that lean forward during active turn.
        let hand_mesh = make_mesh(meshes, Sphere::new(0.088));
        for side in [-1.0_f32, 1.0_f32] {
            let base_pos = Vec3::new(side * 0.30, 0.90, 0.24);
            ch.spawn((
                Mesh3d(hand_mesh.clone()),
                MeshMaterial3d(head_mat.clone()),
                Transform::from_translation(base_pos),
                AvatarHandMarker { side, base_pos },
            ));
        }

        // Customized head.
        spawn_child_mesh(
            ch,
            head_mesh,
            head_mat.clone(),
            Transform::from_xyz(0.0, head_y, 0.0).with_scale(head_scale),
            (),
        );
        // Cat ears for head_shape == 4.
        if p.head_shape % 6 == 4 {
            let ear_mesh = make_mesh(meshes, Cone::new(0.075, 0.16));
            for side in [-1.0_f32, 1.0_f32] {
                spawn_child_mesh(
                    ch,
                    ear_mesh.clone(),
                    head_mat.clone(),
                    Transform::from_xyz(side * 0.15, head_y + 0.22, 0.0)
                        .with_rotation(Quat::from_rotation_z(-side * 0.28)),
                    (),
                );
            }
        }

        // Faceplate / Selfie disc facing inward (+Z).
        let face_mesh = make_mesh(meshes, Plane3d::new(Vec3::Z, Vec2::splat(0.165)));
        spawn_child_mesh(
            ch,
            face_mesh,
            face_mat,
            Transform::from_xyz(0.0, head_y - 0.01, face_z_offset),
            (),
        );

        // 3D Hair (`profile.hair` 1..5).
        match p.hair % 6 {
            1 => {
                // Short cap
                let m = make_mesh(meshes, Sphere::new(0.235));
                spawn_child_mesh(
                    ch,
                    m,
                    hair_mat,
                    Transform::from_xyz(0.0, head_y + 0.08, -0.05)
                        .with_scale(Vec3::new(1.02, 0.72, 1.0)),
                    (),
                );
            }
            2 => {
                // Spiky
                let spike = make_mesh(meshes, Cone::new(0.055, 0.16));
                for (ox, tilt_z, tilt_x) in [
                    (-0.12, 0.45, 0.15),
                    (-0.05, 0.18, -0.1),
                    (0.0, 0.0, 0.18),
                    (0.06, -0.22, -0.12),
                    (0.13, -0.48, 0.12),
                ] {
                    spawn_child_mesh(
                        ch,
                        spike.clone(),
                        hair_mat.clone(),
                        Transform::from_xyz(ox, head_y + 0.24, -0.02).with_rotation(
                            Quat::from_rotation_z(tilt_z) * Quat::from_rotation_x(tilt_x),
                        ),
                        (),
                    );
                }
            }
            3 => {
                // Bob sides
                let crown = make_mesh(meshes, Sphere::new(0.235));
                let side_m = make_mesh(meshes, Capsule3d::new(0.075, 0.20));
                spawn_child_mesh(
                    ch,
                    crown,
                    hair_mat.clone(),
                    Transform::from_xyz(0.0, head_y + 0.07, -0.06)
                        .with_scale(Vec3::new(1.05, 0.75, 1.0)),
                    (),
                );
                for s in [-1.0_f32, 1.0_f32] {
                    spawn_child_mesh(
                        ch,
                        side_m.clone(),
                        hair_mat.clone(),
                        Transform::from_xyz(s * 0.21, head_y - 0.02, -0.02),
                        (),
                    );
                }
            }
            4 => {
                // Curly puffs
                let puff = make_mesh(meshes, Sphere::new(0.105));
                for (ox, oy, oz) in [
                    (-0.14, 0.19, -0.04),
                    (0.0, 0.23, -0.04),
                    (0.14, 0.19, -0.04),
                    (-0.18, 0.08, -0.08),
                    (0.18, 0.08, -0.08),
                ] {
                    spawn_child_mesh(
                        ch,
                        puff.clone(),
                        hair_mat.clone(),
                        Transform::from_xyz(ox, head_y + oy, oz),
                        (),
                    );
                }
            }
            5 => {
                // Ponytail
                let crown = make_mesh(meshes, Sphere::new(0.225));
                let tail = make_mesh(meshes, Capsule3d::new(0.065, 0.24));
                spawn_child_mesh(
                    ch,
                    crown,
                    hair_mat.clone(),
                    Transform::from_xyz(0.0, head_y + 0.07, -0.05)
                        .with_scale(Vec3::new(1.0, 0.72, 1.0)),
                    (),
                );
                spawn_child_mesh(
                    ch,
                    tail,
                    hair_mat,
                    Transform::from_xyz(0.0, head_y - 0.04, -0.27)
                        .with_rotation(Quat::from_rotation_x(-0.35)),
                    (),
                );
            }
            _ => {}
        }

        // 3D Hats (`profile.hat` 1..6).
        match p.hat % 7 {
            1 => {
                // Cap + brim
                let dome = make_mesh(meshes, Sphere::new(0.23));
                let brim = make_mesh(meshes, Cuboid::new(0.28, 0.032, 0.20));
                spawn_child_mesh(
                    ch,
                    dome,
                    hat_accent_mat.clone(),
                    Transform::from_xyz(0.0, head_y + 0.15, -0.01)
                        .with_scale(Vec3::new(1.02, 0.56, 1.02)),
                    (),
                );
                spawn_child_mesh(
                    ch,
                    brim,
                    hat_accent_mat,
                    Transform::from_xyz(0.0, head_y + 0.14, 0.21)
                        .with_rotation(Quat::from_rotation_x(0.08)),
                    (),
                );
            }
            2 => {
                // Beanie + pom
                let beanie = make_mesh(meshes, Sphere::new(0.23));
                let pom = make_mesh(meshes, Sphere::new(0.065));
                spawn_child_mesh(
                    ch,
                    beanie,
                    hat_accent_mat.clone(),
                    Transform::from_xyz(0.0, head_y + 0.17, -0.01)
                        .with_scale(Vec3::new(1.02, 0.76, 1.02)),
                    (),
                );
                spawn_child_mesh(
                    ch,
                    pom,
                    gold_mat.clone(),
                    Transform::from_xyz(0.0, head_y + 0.36, -0.02),
                    (),
                );
            }
            3 => {
                // Metallic crown
                let band = make_built_mesh(
                    meshes,
                    Cylinder::new(0.185, 0.09).mesh().resolution(16).build(),
                );
                let tip = make_mesh(meshes, Cone::new(0.055, 0.12));
                spawn_child_mesh(
                    ch,
                    band,
                    gold_mat.clone(),
                    Transform::from_xyz(0.0, head_y + 0.24, 0.0),
                    (),
                );
                for i in 0..4 {
                    let a = i as f32 * FRAC_PI_2;
                    spawn_child_mesh(
                        ch,
                        tip.clone(),
                        gold_mat.clone(),
                        Transform::from_xyz(a.sin() * 0.14, head_y + 0.32, a.cos() * 0.14),
                        (),
                    );
                }
            }
            4 => {
                // Top hat + ribbon
                let brim = make_mesh(meshes, Cylinder::new(0.28, 0.035));
                let cyl = make_mesh(meshes, Cylinder::new(0.165, 0.30));
                let ribbon = make_mesh(meshes, Cylinder::new(0.172, 0.045));
                spawn_child_mesh(
                    ch,
                    brim,
                    dark_gloss_mat.clone(),
                    Transform::from_xyz(0.0, head_y + 0.21, 0.0),
                    (),
                );
                spawn_child_mesh(
                    ch,
                    cyl,
                    dark_gloss_mat.clone(),
                    Transform::from_xyz(0.0, head_y + 0.36, 0.0),
                    (),
                );
                spawn_child_mesh(
                    ch,
                    ribbon,
                    hat_accent_mat,
                    Transform::from_xyz(0.0, head_y + 0.25, 0.0),
                    (),
                );
            }
            5 => {
                // Wizard hat
                let brim = make_mesh(meshes, Cylinder::new(0.32, 0.03));
                let cone = make_mesh(meshes, Cone::new(0.19, 0.44));
                let wiz_mat = materials.add(StandardMaterial {
                    base_color: Color::srgb(0.32, 0.20, 0.68),
                    perceptual_roughness: 0.42,
                    ..default()
                });
                spawn_child_mesh(
                    ch,
                    brim,
                    wiz_mat.clone(),
                    Transform::from_xyz(0.0, head_y + 0.20, 0.0),
                    (),
                );
                spawn_child_mesh(
                    ch,
                    cone,
                    wiz_mat,
                    Transform::from_xyz(0.0, head_y + 0.42, -0.02)
                        .with_rotation(Quat::from_rotation_x(-0.14)),
                    (),
                );
            }
            6 => {
                // Floating gold halo
                spawn_child_mesh(
                    ch,
                    assets.halo_mesh.clone(),
                    gold_mat.clone(),
                    Transform::from_xyz(0.0, head_y + 0.36, 0.0).with_scale(Vec3::splat(0.76)),
                    (),
                );
            }
            _ => {}
        }

        // 3D Glasses (`profile.glasses` 1..4) or bot visor fallback.
        match p.glasses % 5 {
            1 => {
                let rim = make_mesh(meshes, Torus::new(0.052, 0.068));
                for s in [-1.0_f32, 1.0_f32] {
                    spawn_child_mesh(
                        ch,
                        rim.clone(),
                        gold_mat.clone(),
                        Transform::from_xyz(s * 0.068, head_y + 0.015, face_z_offset + 0.022)
                            .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                        (),
                    );
                }
            }
            2 => {
                let shades = make_mesh(meshes, Cuboid::new(0.24, 0.075, 0.04));
                spawn_child_mesh(
                    ch,
                    shades,
                    dark_gloss_mat,
                    Transform::from_xyz(0.0, head_y + 0.015, face_z_offset + 0.024),
                    (),
                );
            }
            3 => {
                spawn_child_mesh(
                    ch,
                    assets.bot_visor_mesh.clone(),
                    assets.bot_visor_mat.clone(),
                    Transform::from_xyz(0.0, head_y + 0.015, face_z_offset + 0.018),
                    (),
                );
            }
            4 => {
                let mono = make_mesh(meshes, Torus::new(0.055, 0.072));
                spawn_child_mesh(
                    ch,
                    mono,
                    gold_mat,
                    Transform::from_xyz(0.07, head_y + 0.015, face_z_offset + 0.024)
                        .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                    (),
                );
            }
            _ => {
                if seat.is_bot {
                    spawn_child_mesh(
                        ch,
                        assets.bot_visor_mesh.clone(),
                        assets.bot_visor_mat.clone(),
                        Transform::from_xyz(0.0, head_y + 0.015, face_z_offset + 0.012)
                            .with_rotation(Quat::from_rotation_y(PI * 0.0)),
                        (),
                    );
                }
            }
        }

        // Active-turn overhead halo & highlight beacon.
        ch.spawn((
            Mesh3d(assets.halo_mesh.clone()),
            MeshMaterial3d(assets.halo_active_mat.clone()),
            Transform::from_xyz(0.0, head_y + 0.42, 0.0),
            halo_vis,
            AvatarHaloMarker,
        ));
        ch.spawn((
            Mesh3d(assets.beacon_mesh.clone()),
            MeshMaterial3d(assets.beacon_mat.clone()),
            Transform::from_xyz(0.0, head_y + 0.68, 0.0),
            beacon_vis,
            AvatarBeaconMarker,
        ));
    });
}
