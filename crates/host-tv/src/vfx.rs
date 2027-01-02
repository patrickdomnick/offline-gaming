//! Lightweight GTX-1650-friendly 3D VFX particle system:
//! drifting pendant-beam dust motes plus event-driven celebratory spark bursts,
//! fiery embers, and swap shimmers keyed directly off `SfxCueMessage`.

use crate::bridge::{LatestTvState, SfxCueMessage};
use crate::graphics::{GraphicsSettings, GraphicsTier};
use crate::scene::{TABLE_SURFACE_Y, parse_hex_color};
use crate::settings::HostSettings;
use bevy::prelude::*;
use platform_core::SfxCue;
use std::f32::consts::TAU;

const MAX_DUST_MOTES: usize = 36;
const MAX_BURST_PARTICLES: usize = 96;

#[derive(Component, Debug, Clone)]
pub struct DustMote {
    pub base_pos: Vec3,
    pub speed: f32,
    pub phase: f32,
    pub drift_radius: f32,
}

#[derive(Component, Debug, Clone)]
pub struct BurstParticle {
    pub vel: Vec3,
    pub gravity: f32,
    pub elapsed: f32,
    pub lifetime: f32,
    pub base_scale: f32,
}

#[derive(Resource)]
pub struct VfxAssets {
    pub mote_mesh: Handle<Mesh>,
    pub spark_mesh: Handle<Mesh>,
    pub mote_mat: Handle<StandardMaterial>,
    pub gold_mat: Handle<StandardMaterial>,
    pub ember_mat: Handle<StandardMaterial>,
    pub cyan_mat: Handle<StandardMaterial>,
    pub magenta_mat: Handle<StandardMaterial>,
    pub seed: u32,
}

impl VfxAssets {
    fn next_f32(&mut self) -> f32 {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        ((self.seed >> 8) & 0xFFFF) as f32 / 65535.0
    }
}

/// Spawns shared particle meshes/materials and gentle floating dust motes beneath the pendant lamp.
pub fn setup_studio_vfx(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mote_mesh = meshes.add(Sphere::new(0.022));
    let spark_mesh = meshes.add(Cuboid::new(0.055, 0.055, 0.055));

    let mote_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.94, 0.78, 0.48),
        emissive: LinearRgba::new(1.8, 1.5, 0.95, 1.0),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let gold_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.84, 0.25),
        emissive: LinearRgba::new(6.0, 4.2, 0.8, 1.0),
        unlit: true,
        ..default()
    });
    let ember_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.34, 0.14),
        emissive: LinearRgba::new(7.5, 1.8, 0.4, 1.0),
        unlit: true,
        ..default()
    });
    let cyan_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.15, 0.92, 1.0),
        emissive: LinearRgba::new(0.6, 4.8, 6.2, 1.0),
        unlit: true,
        ..default()
    });
    let magenta_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.24, 0.68),
        emissive: LinearRgba::new(6.4, 0.8, 3.6, 1.0),
        unlit: true,
        ..default()
    });

    let mut seed = 0xCAFE_BABEu32;
    let mut rand = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((seed >> 8) & 0xFFFF) as f32 / 65535.0
    };

    for _ in 0..MAX_DUST_MOTES {
        let angle = rand() * TAU;
        let radius = rand() * 3.8;
        let base_pos = Vec3::new(
            angle.cos() * radius,
            TABLE_SURFACE_Y + 0.6 + rand() * 3.6,
            angle.sin() * radius * 0.78 - 0.3,
        );
        commands.spawn((
            Mesh3d(mote_mesh.clone()),
            MeshMaterial3d(mote_mat.clone()),
            Transform::from_translation(base_pos).with_scale(Vec3::splat(0.65 + rand() * 0.9)),
            DustMote {
                base_pos,
                speed: 0.35 + rand() * 0.65,
                phase: rand() * TAU,
                drift_radius: 0.14 + rand() * 0.24,
            },
            bevy::light::NotShadowCaster,
        ));
    }

    commands.insert_resource(VfxAssets {
        mote_mesh,
        spark_mesh,
        mote_mat,
        gold_mat,
        ember_mat,
        cyan_mat,
        magenta_mat,
        seed,
    });
}

/// Spawns short-lived emissive 3D particle bursts in response to dramatic [`SfxCueMessage`]s.
pub fn spawn_sfx_vfx_bursts(
    mut commands: Commands,
    mut reader: MessageReader<SfxCueMessage>,
    assets: Option<ResMut<VfxAssets>>,
    tv_state: Res<LatestTvState>,
    settings: Option<Res<HostSettings>>,
    graphics: Option<Res<GraphicsSettings>>,
    existing_q: Query<Entity, With<BurstParticle>>,
) {
    let reduced = settings.as_ref().is_some_and(|s| s.reduced_motion);
    let low_tier = graphics
        .as_ref()
        .is_some_and(|g| g.active_tier == GraphicsTier::Low);
    let Some(mut vfx) = assets else {
        reader.clear();
        return;
    };
    if reduced || low_tier {
        reader.clear();
        return;
    }

    let mut active_count = existing_q.iter().count();
    let origin = Vec3::new(0.0, TABLE_SURFACE_Y + 0.45, -0.35);

    for SfxCueMessage(cue) in reader.read() {
        let (count, mat, speed, lift, gravity) = match cue {
            SfxCue::Victory | SfxCue::FlipSeven | SfxCue::RoundEnd => {
                (28usize, vfx.gold_mat.clone(), 3.6, 4.8, 7.2)
            }
            SfxCue::ColumnClear | SfxCue::TrickWon => {
                (18usize, vfx.gold_mat.clone(), 2.8, 3.6, 6.5)
            }
            SfxCue::Explosion | SfxCue::Kamikaze => (34usize, vfx.ember_mat.clone(), 5.2, 4.2, 9.0),
            SfxCue::Bust | SfxCue::Penalty | SfxCue::DrawPenalty => {
                (16usize, vfx.ember_mat.clone(), 2.6, 2.8, 8.0)
            }
            SfxCue::CaboCalled | SfxCue::UnoCalled | SfxCue::NopeInterrupt => {
                (22usize, vfx.magenta_mat.clone(), 3.4, 3.5, 6.5)
            }
            SfxCue::CardSwap | SfxCue::AbilityTrigger | SfxCue::Defuse => {
                (14usize, vfx.cyan_mat.clone(), 2.4, 2.6, 5.5)
            }
            _ => continue,
        };

        let tint_accent = tv_state
            .table_scene()
            .and_then(|s| s.banner_accent_hex.as_deref())
            .and_then(parse_hex_color);
        let _ = tint_accent;

        for _ in 0..count {
            if active_count >= MAX_BURST_PARTICLES {
                break;
            }
            active_count += 1;
            let a = vfx.next_f32() * TAU;
            let r = 0.35 + vfx.next_f32() * 0.65;
            let vel = Vec3::new(
                a.cos() * speed * r,
                lift * (0.55 + vfx.next_f32() * 0.65),
                a.sin() * speed * r,
            );
            let scale = 0.65 + vfx.next_f32() * 0.85;
            commands.spawn((
                Mesh3d(vfx.spark_mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(origin).with_scale(Vec3::splat(scale)),
                BurstParticle {
                    vel,
                    gravity,
                    elapsed: 0.0,
                    lifetime: 0.55 + vfx.next_f32() * 0.45,
                    base_scale: scale,
                },
                bevy::light::NotShadowCaster,
            ));
        }
    }
}

type MoteFilter = (With<DustMote>, Without<BurstParticle>);
type BurstFilter = (With<BurstParticle>, Without<DustMote>);

/// Animates floating dust motes and physics-driven burst particles.
pub fn animate_studio_vfx(
    mut commands: Commands,
    time: Res<Time>,
    settings: Option<Res<HostSettings>>,
    graphics: Option<Res<GraphicsSettings>>,
    mut mote_q: Query<(&DustMote, &mut Transform, &mut Visibility), MoteFilter>,
    mut burst_q: Query<(Entity, &mut BurstParticle, &mut Transform), BurstFilter>,
) {
    let dt = time.delta_secs().min(0.05);
    let elapsed = time.elapsed_secs();
    let hide_motes = settings.as_ref().is_some_and(|s| s.reduced_motion)
        || graphics
            .as_ref()
            .is_some_and(|g| g.active_tier == GraphicsTier::Low);

    for (mote, mut tf, mut vis) in &mut mote_q {
        *vis = if hide_motes {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
        if hide_motes {
            continue;
        }
        let t = elapsed * mote.speed + mote.phase;
        tf.translation = mote.base_pos
            + Vec3::new(
                t.sin() * mote.drift_radius,
                (t * 0.7).cos() * 0.22,
                (t * 0.5).cos() * mote.drift_radius,
            );
    }

    for (entity, mut p, mut tf) in &mut burst_q {
        p.elapsed += dt;
        let t = (p.elapsed / p.lifetime).clamp(0.0, 1.0);
        if t >= 1.0 {
            commands.entity(entity).despawn();
            continue;
        }
        p.vel.y -= p.gravity * dt;
        tf.translation += p.vel * dt;
        tf.rotate_local_x(dt * 7.0);
        tf.rotate_local_y(dt * 9.0);
        let fade = (1.0 - t).powf(0.8);
        tf.scale = Vec3::splat(p.base_scale * fade);
    }
}
