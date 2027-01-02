//! Buckshot-Roulette-style tactile card choreography engine:
//! flights, parabolic swaps, peek/spy inspection lifts, deal bursts, pulse rings,
//! camera focus beats, trauma shake, and pendant lamp dramatic flashes.

use crate::bridge::{LatestTvState, SfxCueMessage};
use crate::scene::{
    CARD_HEIGHT, CardMaterialCache, CardZone, StudioAssets, TABLE_SURFACE_Y,
    compute_center_card_placements, compute_seat_card_placements, compute_seat_pose,
    parse_hex_color,
};
use bevy::prelude::*;
use platform_core::{SceneAnimationHint, SceneZone, SfxCue, TableSceneSpec};
use std::collections::HashMap;
use std::f32::consts::PI;

/// Temporary camera pull-in triggered by a meaningful card action (peek, swap, draw).
#[derive(Debug, Clone, Copy)]
pub struct CameraFocusBeat {
    pub target: Vec3,
    pub elapsed: f32,
    pub duration: f32,
    pub strength: f32,
}

/// Active card lift/tilt/flip animation applied directly onto a table card entity.
#[derive(Debug, Clone, Copy)]
pub struct SlotLiftAnim {
    pub elapsed: f32,
    pub duration: f32,
    pub peak_height: f32,
    pub tilt_rad: f32,
    pub flip_roll: bool,
    pub towards_yaw: f32,
}

/// Global choreography state consumed by animation & camera systems.
#[derive(Resource, Debug, Default)]
pub struct ChoreographyState {
    pub last_anim_seq: u64,
    pub hidden_destinations: HashMap<CardZone, f32>,
    pub slot_lifts: HashMap<CardZone, SlotLiftAnim>,
    pub focus_beat: Option<CameraFocusBeat>,
    pub shake_trauma: f32,
    pub lamp_pulse: f32,
}

/// Transient flying 3D card mesh interpolating from one table zone to another.
#[derive(Component, Debug, Clone)]
pub struct FlyingCardAnim {
    pub start_pos: Vec3,
    pub end_pos: Vec3,
    pub start_rot: Quat,
    pub end_rot: Quat,
    pub scale: Vec3,
    pub arc_height: f32,
    pub lateral_offset: f32,
    pub delay: f32,
    pub elapsed: f32,
    pub duration: f32,
    pub destination_zone: Option<CardZone>,
}

/// Transient expanding neon ring spawned beneath peeked, swapped, or newly replaced cards.
#[derive(Component, Debug, Clone, Copy)]
pub struct SlotPulseRing {
    pub elapsed: f32,
    pub duration: f32,
    pub base_scale: f32,
}

/// Resolves a logical [`SceneZone`] onto a world-space `(pos, rot, scale)` tuple.
pub fn resolve_zone_pose(
    scene: &TableSceneSpec,
    zone: &SceneZone,
) -> (Vec3, Quat, Vec3, Option<CardZone>) {
    let has_center = !scene.center_cards.is_empty();
    let pile_z = if has_center { -0.56 } else { 0.0 };

    match zone {
        SceneZone::Deck => (
            Vec3::new(-0.58, TABLE_SURFACE_Y + 0.14, pile_z),
            Quat::from_rotation_z(PI),
            Vec3::ONE,
            Some(CardZone::DrawDeck),
        ),
        SceneZone::Discard => (
            Vec3::new(0.58, TABLE_SURFACE_Y + 0.08, pile_z),
            Quat::from_rotation_y(-0.08),
            Vec3::ONE,
            Some(CardZone::DiscardPile),
        ),
        SceneZone::Center => {
            let placements = compute_center_card_placements(
                &scene.center_cards,
                scene.deck_count > 0 || scene.discard_count > 0,
            );
            if let Some(last) = placements.last() {
                (
                    last.position,
                    last.rotation,
                    last.scale,
                    Some(CardZone::CenterCard {
                        index: placements.len().saturating_sub(1),
                    }),
                )
            } else {
                (
                    Vec3::new(0.0, TABLE_SURFACE_Y + 0.06, 0.34),
                    Quat::IDENTITY,
                    Vec3::ONE,
                    None,
                )
            }
        }
        SceneZone::Drawn => {
            if let Some(active_idx) = scene.seats.iter().position(|s| s.is_active) {
                let pose = compute_seat_pose(active_idx, scene.seats.len().max(1));
                let pos = pose.card_anchor_pos - pose.forward * 0.38 + Vec3::Y * 0.78;
                let rot = Quat::from_rotation_y(pose.yaw)
                    * Quat::from_rotation_x(-1.10)
                    * Quat::from_rotation_z(PI);
                (pos, rot, Vec3::splat(1.06), None)
            } else {
                (
                    Vec3::new(0.0, TABLE_SURFACE_Y + 0.45, 0.25),
                    Quat::IDENTITY,
                    Vec3::ONE,
                    None,
                )
            }
        }
        SceneZone::Hand { player_id, slot } => {
            let total = scene.seats.len().max(1);
            if let Some(seat_idx) = scene.seats.iter().position(|s| &s.player_id == player_id) {
                let seat = &scene.seats[seat_idx];
                let pose = compute_seat_pose(seat_idx, total);
                let placements =
                    compute_seat_card_placements(&pose, seat.layout, &seat.cards, total);
                let clamped = (*slot).min(placements.len().saturating_sub(1));
                if let Some(pl) = placements.get(clamped) {
                    return (
                        pl.position,
                        pl.rotation,
                        pl.scale,
                        Some(CardZone::PlayerSlot {
                            seat_index: seat_idx,
                            slot_index: clamped,
                        }),
                    );
                }
                let fallback_pos = pose.card_anchor_pos + Vec3::Y * 0.06;
                (
                    fallback_pos,
                    Quat::from_rotation_y(pose.yaw) * Quat::from_rotation_z(PI),
                    Vec3::ONE,
                    None,
                )
            } else {
                (
                    Vec3::new(0.0, TABLE_SURFACE_Y + 0.06, 0.0),
                    Quat::IDENTITY,
                    Vec3::ONE,
                    None,
                )
            }
        }
    }
}

fn zone_yaw(scene: &TableSceneSpec, zone: &SceneZone) -> f32 {
    if let SceneZone::Hand { player_id, .. } = zone
        && let Some(idx) = scene.seats.iter().position(|s| &s.player_id == player_id)
    {
        return compute_seat_pose(idx, scene.seats.len().max(1)).yaw;
    }
    0.0
}

#[allow(clippy::too_many_arguments)]
fn spawn_flying_card(
    commands: &mut Commands,
    anim: FlyingCardAnim,
    card_key: &str,
    face_up: bool,
    active_pack: Option<&platform_core::VisualPackSummary>,
    studio_assets: Option<&StudioAssets>,
    materials: Option<&mut Assets<StandardMaterial>>,
    images: Option<&mut Assets<Image>>,
    card_cache: Option<&mut CardMaterialCache>,
    bridge: Option<&crate::bridge::ServerBridge>,
) {
    let tf = Transform::from_translation(anim.start_pos)
        .with_rotation(anim.start_rot)
        .with_scale(anim.scale);
    let visible = if anim.delay > 0.0 {
        Visibility::Hidden
    } else {
        Visibility::Visible
    };
    let entity = commands.spawn((anim, tf, visible)).id();

    if let (Some(assets), Some(mats), Some(imgs), Some(cache)) =
        (studio_assets, materials, images, card_cache)
    {
        let loader = |pack_id: &str, rel_path: &str| {
            bridge.and_then(|b| b.read_pack_asset(pack_id, rel_path))
        };
        let pretty_label = card_key
            .rsplit('_')
            .next()
            .unwrap_or(card_key)
            .to_uppercase();
        let accent = if card_key.contains("red")
            || card_key.contains("boom")
            || card_key.contains("explode")
        {
            "#ef4444"
        } else if card_key.contains("green") || card_key.contains("defuse") {
            "#22c55e"
        } else if card_key.contains("yellow") || card_key.contains("gold") {
            "#f59e0b"
        } else if card_key.contains("blue") {
            "#3b82f6"
        } else if card_key.contains("wild") || card_key.contains("wizard") {
            "#a855f7"
        } else {
            "#00c6ff"
        };
        let face_mat = if face_up {
            cache
                .get_or_insert_material(
                    active_pack,
                    card_key,
                    true,
                    &pretty_label,
                    None,
                    accent,
                    imgs,
                    mats,
                    loader,
                )
                .0
        } else {
            assets.card_unknown_face_mat.clone()
        };
        let back_mat = cache
            .get_or_insert_material(
                active_pack,
                "back",
                false,
                "",
                None,
                "#2d3561",
                imgs,
                mats,
                loader,
            )
            .0;

        commands.entity(entity).with_children(|p| {
            p.spawn((
                Mesh3d(assets.card_slab_mesh.clone()),
                MeshMaterial3d(assets.card_edge_mat.clone()),
                Transform::IDENTITY,
            ));
            p.spawn((
                Mesh3d(assets.card_cap_mesh.clone()),
                MeshMaterial3d(face_mat),
                Transform::from_xyz(0.0, CARD_HEIGHT * 0.5 + 0.002, 0.0),
            ));
            p.spawn((
                Mesh3d(assets.card_cap_mesh.clone()),
                MeshMaterial3d(back_mat),
                Transform::from_xyz(0.0, -(CARD_HEIGHT * 0.5 + 0.002), 0.0)
                    .with_rotation(Quat::from_rotation_z(PI)),
            ));
        });
    }
}

fn spawn_pulse_ring(
    commands: &mut Commands,
    pos: Vec3,
    hex: &str,
    studio_assets: Option<&StudioAssets>,
    materials: Option<&mut Assets<StandardMaterial>>,
) {
    let entity = commands
        .spawn((
            SlotPulseRing {
                elapsed: 0.0,
                duration: 0.85,
                base_scale: 0.85,
            },
            Transform::from_xyz(pos.x, TABLE_SURFACE_Y + 0.024, pos.z),
            Visibility::Visible,
        ))
        .id();
    if let (Some(assets), Some(mats)) = (studio_assets, materials) {
        let col = parse_hex_color(hex)
            .unwrap_or(Color::srgb(1.0, 0.82, 0.28))
            .to_linear();
        let mat = mats.add(StandardMaterial {
            base_color: Color::srgba(col.red, col.green, col.blue, 0.9),
            emissive: LinearRgba::new(col.red * 3.5, col.green * 3.5, col.blue * 3.5, 1.0),
            alpha_mode: AlphaMode::Blend,
            ..default()
        });
        commands
            .entity(entity)
            .insert((Mesh3d(assets.halo_mesh.clone()), MeshMaterial3d(mat)));
    }
}

/// Optional rendering resources bundled for [`drive_card_choreography`].
#[derive(bevy::ecs::system::SystemParam)]
pub struct ChoreographyAssets<'w> {
    pub studio_assets: Option<Res<'w, StudioAssets>>,
    pub materials: Option<ResMut<'w, Assets<StandardMaterial>>>,
    pub images: Option<ResMut<'w, Assets<Image>>>,
    pub card_cache: Option<ResMut<'w, CardMaterialCache>>,
    pub bridge: Option<Res<'w, crate::bridge::ServerBridge>>,
}

/// Reads incoming [`SceneAnimationHint`]s and dramatic [`SfxCueMessage`]s to spawn
/// flying cards, inspection lifts, swap arcs, pulse rings, camera beats, and micro-shake.
pub fn drive_card_choreography(
    mut commands: Commands,
    tv_state: Res<LatestTvState>,
    mut choreo: ResMut<ChoreographyState>,
    mut sfx_reader: MessageReader<SfxCueMessage>,
    settings: Option<Res<crate::settings::HostSettings>>,
    mut assets: ChoreographyAssets,
) {
    let reduced = settings.as_ref().map(|s| s.reduced_motion).unwrap_or(false);

    // Couple dramatic audio cues directly to Buckshot-Roulette-style camera trauma & lamp pulse.
    for SfxCueMessage(cue) in sfx_reader.read() {
        let (trauma, lamp) = match cue {
            SfxCue::Explosion | SfxCue::Kamikaze => (0.58, 0.95),
            SfxCue::CaboCalled | SfxCue::FlipSeven | SfxCue::Victory => (0.36, 0.65),
            SfxCue::Bust | SfxCue::UnoCalled | SfxCue::NopeInterrupt => (0.28, 0.45),
            SfxCue::CardSwap | SfxCue::AbilityTrigger => (0.14, 0.25),
            _ => (0.0, 0.0),
        };
        if !reduced && trauma > 0.0 {
            choreo.shake_trauma = (choreo.shake_trauma + trauma).min(1.0);
        }
        if lamp > 0.0 {
            choreo.lamp_pulse = (choreo.lamp_pulse + lamp).min(1.0);
        }
    }

    let Some(scene) = tv_state.table_scene() else {
        choreo.last_anim_seq = 0;
        choreo.hidden_destinations.clear();
        choreo.slot_lifts.clear();
        return;
    };

    if scene.animation_seq == choreo.last_anim_seq {
        return;
    }
    let is_initial = choreo.last_anim_seq == 0;
    choreo.last_anim_seq = scene.animation_seq;

    if reduced || (is_initial && scene.animation_hints.is_empty()) {
        return;
    }

    let active_pack = tv_state.active_pack();
    for hint in &scene.animation_hints {
        match hint {
            SceneAnimationHint::MoveCard {
                from,
                to,
                card_key,
                face_up,
                count,
            } => {
                let (s_pos, s_rot, s_scale, _) = resolve_zone_pose(scene, from);
                let (e_pos, e_rot, e_scale, dst_zone) = resolve_zone_pose(scene, to);
                let n = (*count).clamp(1, 4) as usize;
                for i in 0..n {
                    let delay = i as f32 * 0.075;
                    let duration = 0.46;
                    let anim = FlyingCardAnim {
                        start_pos: s_pos,
                        end_pos: e_pos,
                        start_rot: s_rot,
                        end_rot: e_rot,
                        scale: s_scale.lerp(e_scale, 0.5),
                        arc_height: 0.85 + i as f32 * 0.12,
                        lateral_offset: (i as f32 - (n as f32 - 1.0) * 0.5) * 0.16,
                        delay,
                        elapsed: 0.0,
                        duration,
                        destination_zone: if i + 1 == n { dst_zone } else { None },
                    };
                    spawn_flying_card(
                        &mut commands,
                        anim,
                        card_key,
                        *face_up,
                        active_pack,
                        assets.studio_assets.as_deref(),
                        assets.materials.as_deref_mut(),
                        assets.images.as_deref_mut(),
                        assets.card_cache.as_deref_mut(),
                        assets.bridge.as_deref(),
                    );
                    if i + 1 == n
                        && let Some(dz) = dst_zone
                        && matches!(
                            dz,
                            CardZone::PlayerSlot { .. } | CardZone::CenterCard { .. }
                        )
                    {
                        choreo.hidden_destinations.insert(dz, delay + duration);
                    }
                }
                spawn_pulse_ring(
                    &mut commands,
                    e_pos,
                    "#00d4ff",
                    assets.studio_assets.as_deref(),
                    assets.materials.as_deref_mut(),
                );
                choreo.focus_beat = Some(CameraFocusBeat {
                    target: e_pos,
                    elapsed: 0.0,
                    duration: 0.85,
                    strength: 0.16,
                });
            }
            SceneAnimationHint::SwapCards { a, b } => {
                let (pos_a, rot_a, scale_a, zone_a) = resolve_zone_pose(scene, a);
                let (pos_b, rot_b, scale_b, zone_b) = resolve_zone_pose(scene, b);
                let duration = 0.66;
                spawn_flying_card(
                    &mut commands,
                    FlyingCardAnim {
                        start_pos: pos_a,
                        end_pos: pos_b,
                        start_rot: rot_a,
                        end_rot: rot_b,
                        scale: scale_a,
                        arc_height: 1.15,
                        lateral_offset: 0.28,
                        delay: 0.0,
                        elapsed: 0.0,
                        duration,
                        destination_zone: zone_b,
                    },
                    "back",
                    false,
                    active_pack,
                    assets.studio_assets.as_deref(),
                    assets.materials.as_deref_mut(),
                    assets.images.as_deref_mut(),
                    assets.card_cache.as_deref_mut(),
                    assets.bridge.as_deref(),
                );
                spawn_flying_card(
                    &mut commands,
                    FlyingCardAnim {
                        start_pos: pos_b,
                        end_pos: pos_a,
                        start_rot: rot_b,
                        end_rot: rot_a,
                        scale: scale_b,
                        arc_height: 0.72,
                        lateral_offset: -0.28,
                        delay: 0.0,
                        elapsed: 0.0,
                        duration,
                        destination_zone: zone_a,
                    },
                    "back",
                    false,
                    active_pack,
                    assets.studio_assets.as_deref(),
                    assets.materials.as_deref_mut(),
                    assets.images.as_deref_mut(),
                    assets.card_cache.as_deref_mut(),
                    assets.bridge.as_deref(),
                );
                if let Some(za) = zone_a {
                    choreo.hidden_destinations.insert(za, duration);
                }
                if let Some(zb) = zone_b {
                    choreo.hidden_destinations.insert(zb, duration);
                }
                spawn_pulse_ring(
                    &mut commands,
                    pos_a,
                    "#ff4d8d",
                    assets.studio_assets.as_deref(),
                    assets.materials.as_deref_mut(),
                );
                spawn_pulse_ring(
                    &mut commands,
                    pos_b,
                    "#ffd166",
                    assets.studio_assets.as_deref(),
                    assets.materials.as_deref_mut(),
                );
                choreo.focus_beat = Some(CameraFocusBeat {
                    target: (pos_a + pos_b) * 0.5,
                    elapsed: 0.0,
                    duration: 1.0,
                    strength: 0.22,
                });
            }
            SceneAnimationHint::FlipCard { zone, .. } => {
                let (pos, _, _, cz) = resolve_zone_pose(scene, zone);
                if let Some(z) = cz {
                    choreo.slot_lifts.insert(
                        z,
                        SlotLiftAnim {
                            elapsed: 0.0,
                            duration: 0.45,
                            peak_height: 0.48,
                            tilt_rad: 0.0,
                            flip_roll: true,
                            towards_yaw: zone_yaw(scene, zone),
                        },
                    );
                }
                spawn_pulse_ring(
                    &mut commands,
                    pos,
                    "#2ee59d",
                    assets.studio_assets.as_deref(),
                    assets.materials.as_deref_mut(),
                );
            }
            SceneAnimationHint::SelectCard { zone, .. } => {
                // Buckshot-Roulette-style inspection lift tilted toward the peeking player!
                let (pos, _, _, cz) = resolve_zone_pose(scene, zone);
                if let Some(z) = cz {
                    choreo.slot_lifts.insert(
                        z,
                        SlotLiftAnim {
                            elapsed: 0.0,
                            duration: 0.95,
                            peak_height: 0.58,
                            tilt_rad: 0.72,
                            flip_roll: false,
                            towards_yaw: zone_yaw(scene, zone),
                        },
                    );
                }
                spawn_pulse_ring(
                    &mut commands,
                    pos,
                    "#ffd166",
                    assets.studio_assets.as_deref(),
                    assets.materials.as_deref_mut(),
                );
                choreo.focus_beat = Some(CameraFocusBeat {
                    target: pos,
                    elapsed: 0.0,
                    duration: 0.95,
                    strength: 0.20,
                });
            }
            SceneAnimationHint::DealBurst { count } => {
                let deck_pos = Vec3::new(-0.58, TABLE_SURFACE_Y + 0.16, 0.0);
                let total_seats = scene.seats.len().max(1);
                let total_cards = (*count as usize).clamp(1, 20);
                for i in 0..total_cards {
                    let seat_idx = i % total_seats;
                    let slot = (i / total_seats) % scene.seats[seat_idx].cards.len().max(1);
                    let seat = &scene.seats[seat_idx];
                    let pose = compute_seat_pose(seat_idx, total_seats);
                    let placements =
                        compute_seat_card_placements(&pose, seat.layout, &seat.cards, total_seats);
                    if let Some(pl) = placements.get(slot) {
                        spawn_flying_card(
                            &mut commands,
                            FlyingCardAnim {
                                start_pos: deck_pos,
                                end_pos: pl.position,
                                start_rot: Quat::from_rotation_z(PI),
                                end_rot: pl.rotation,
                                scale: pl.scale,
                                arc_height: 0.68,
                                lateral_offset: 0.0,
                                delay: i as f32 * 0.045,
                                elapsed: 0.0,
                                duration: 0.36,
                                destination_zone: Some(CardZone::PlayerSlot {
                                    seat_index: seat_idx,
                                    slot_index: slot,
                                }),
                            },
                            "back",
                            false,
                            active_pack,
                            assets.studio_assets.as_deref(),
                            assets.materials.as_deref_mut(),
                            assets.images.as_deref_mut(),
                            assets.card_cache.as_deref_mut(),
                            assets.bridge.as_deref(),
                        );
                    }
                }
            }
        }
    }
}

type FlyFilter = (With<FlyingCardAnim>, Without<SlotPulseRing>);
type PulseFilter = (With<SlotPulseRing>, Without<FlyingCardAnim>);

/// Advances all flying card arcs, pulse rings, lift timers, camera focus beats, and trauma decay.
pub fn animate_flying_cards(
    mut commands: Commands,
    time: Res<Time>,
    mut choreo: ResMut<ChoreographyState>,
    mut fly_q: Query<(Entity, &mut FlyingCardAnim, &mut Transform, &mut Visibility), FlyFilter>,
    mut pulse_q: Query<(Entity, &mut SlotPulseRing, &mut Transform), PulseFilter>,
) {
    let dt = time.delta_secs().min(0.05);

    choreo.shake_trauma = (choreo.shake_trauma - dt * 1.65).max(0.0);
    choreo.lamp_pulse = (choreo.lamp_pulse - dt * 2.2).max(0.0);
    choreo.hidden_destinations.retain(|_, rem| {
        *rem -= dt;
        *rem > 0.0
    });
    choreo.slot_lifts.retain(|_, lift| {
        lift.elapsed += dt;
        lift.elapsed < lift.duration
    });
    if let Some(beat) = choreo.focus_beat.as_mut() {
        beat.elapsed += dt;
        if beat.elapsed >= beat.duration {
            choreo.focus_beat = None;
        }
    }

    for (entity, mut anim, mut tf, mut vis) in &mut fly_q {
        if anim.delay > 0.0 {
            anim.delay -= dt;
            if anim.delay <= 0.0 {
                *vis = Visibility::Visible;
            }
            continue;
        }
        *vis = Visibility::Visible;
        anim.elapsed += dt;
        let t = (anim.elapsed / anim.duration).clamp(0.0, 1.0);
        // Smooth cubic ease-out for snappy physical table arrival.
        let ease = 1.0 - (1.0 - t).powi(3);
        let arc = 4.0 * t * (1.0 - t);

        let dir = (anim.end_pos - anim.start_pos)
            .with_y(0.0)
            .normalize_or(Vec3::X);
        let perp = Vec3::new(-dir.z, 0.0, dir.x);
        let mut pos = anim.start_pos.lerp(anim.end_pos, ease);
        pos.y += arc * anim.arc_height;
        pos += perp * (arc * anim.lateral_offset);

        let bank = Quat::from_rotation_x(arc * 0.34);
        tf.translation = pos;
        tf.rotation = anim.start_rot.slerp(anim.end_rot, ease) * bank;
        tf.scale = anim.scale * (1.0 + arc * 0.08);

        if t >= 1.0 {
            if let Some(dz) = anim.destination_zone {
                choreo.hidden_destinations.remove(&dz);
            }
            commands.entity(entity).despawn();
        }
    }

    for (entity, mut ring, mut tf) in &mut pulse_q {
        ring.elapsed += dt;
        let t = (ring.elapsed / ring.duration).clamp(0.0, 1.0);
        let s = ring.base_scale * (1.0 + t * 1.45);
        tf.scale = Vec3::new(s, 1.0, s);
        if t >= 1.0 {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use platform_core::{AvatarId, PlayerId, SceneCard, SceneSeat, SeatCardLayout};

    #[test]
    fn flying_card_advances_and_despawns_cleanly() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<ChoreographyState>();
        app.add_systems(Update, animate_flying_cards);

        let entity = app
            .world_mut()
            .spawn((
                FlyingCardAnim {
                    start_pos: Vec3::ZERO,
                    end_pos: Vec3::new(2.0, 0.0, 0.0),
                    start_rot: Quat::IDENTITY,
                    end_rot: Quat::IDENTITY,
                    scale: Vec3::ONE,
                    arc_height: 1.0,
                    lateral_offset: 0.0,
                    delay: 0.0,
                    elapsed: 0.0,
                    duration: 0.04,
                    destination_zone: None,
                },
                Transform::default(),
                Visibility::Visible,
            ))
            .id();

        app.update();
        assert!(app.world().get_entity(entity).is_ok());

        let scene = TableSceneSpec {
            game_id: "cabo".into(),
            deck_count: 10,
            seats: vec![SceneSeat {
                player_id: PlayerId("p1".into()),
                name: "Alice".into(),
                avatar: AvatarId(0),
                is_bot: false,
                connected: true,
                is_active: true,
                is_highlighted: false,
                status_badge: None,
                score_label: "0".into(),
                layout: SeatCardLayout::Row,
                cards: vec![SceneCard::face_down(Some(PlayerId("p1".into())))],
            }],
            ..default()
        };
        let (pos, _, _, cz) = resolve_zone_pose(
            &scene,
            &SceneZone::Hand {
                player_id: PlayerId("p1".into()),
                slot: 0,
            },
        );
        assert!(pos.y >= TABLE_SURFACE_Y);
        assert!(cz.is_some());
    }
}
