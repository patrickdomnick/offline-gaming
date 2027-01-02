//! Adaptive Stage Director: grounded Smart Hero Framing camera, visible-arc seat layout
//! (so no living-room avatar is ever cropped behind the TV camera!), and phase-specific
//! card morphs (`ActiveHeroGrid`, `EscalationLane`, `DuelFocus`, `HazardShowdown`, `TrickArena`).

use crate::scene::{CARD_HEIGHT, CARD_LENGTH, CARD_WIDTH, SeatPose, TABLE_SURFACE_Y};
use bevy::prelude::*;
use platform_core::{
    PlayerId, PlayerPresence, PresenceActivity, SceneCard, StageMode, TableSceneSpec,
};
use std::collections::BTreeMap;
use std::f32::consts::PI;

/// Desired camera position and look-at target computed by the Adaptive Stage Director.
#[derive(Debug, Clone, Copy)]
pub struct DirectedCamera {
    pub position: Vec3,
    pub look_at: Vec3,
    pub fov_bias: f32,
}

/// Computes a couch-grounded living-room seating angle (in radians around `+Y`, where `PI` is far
/// across the table facing the camera at `+Z`).
///
/// Crucially, 1–4 players sit strictly across the **visible far/side arc** so EVERY player's
/// avatar, hat, face, hands, and body language remain cleanly framed on screen simultaneously.
/// 5–8 players widen gracefully around a stadium arc.
pub fn visible_arc_angle(seat_index: usize, total_seats: usize) -> f32 {
    if total_seats <= 1 {
        return PI;
    }
    if total_seats >= 5 {
        let step = std::f32::consts::TAU / total_seats as f32;
        return PI + step * (seat_index as f32) + step * 0.5;
    }
    let t = (seat_index as f32) / ((total_seats - 1) as f32);
    // Span symmetrically across -half_span..+half_span around PI (far center facing +Z camera).
    let half_span = match total_seats {
        2 => 0.88, // ~50° each side — cozy head-to-head duel
        3 => 1.18, // ~68° each side — classic 3-seat broadcast arc (left, center, right!)
        _ => 1.32, // ~76° each side — all 4 avatars clearly visible above table!
    };
    PI - half_span + t * (2.0 * half_span)
}

/// Computes the camera target for Lobby, Podium, and every active [`StageMode`].
pub fn compute_directed_camera(
    scene: Option<&TableSceneSpec>,
    elapsed: f32,
    follow_active: bool,
    reduced_motion: bool,
) -> DirectedCamera {
    let breathe_x = if reduced_motion {
        0.0
    } else {
        (elapsed * 0.28).sin() * 0.22
    };
    let breathe_y = if reduced_motion {
        0.0
    } else {
        (elapsed * 0.36).cos() * 0.08
    };

    let Some(scene) = scene else {
        // Living 3D Lobby: offset camera slightly so the open left/center frames ALL avatars
        // cleanly beside the compact right-hand QR/lobby rail!
        let sway = if reduced_motion {
            0.0
        } else {
            (elapsed * 0.20).sin() * 0.55
        };
        return DirectedCamera {
            position: Vec3::new(1.85 + sway, 5.15, 12.2),
            look_at: Vec3::new(1.65, 1.05, -0.65),
            fov_bias: 0.0,
        };
    };

    if scene.show_podium || scene.stage_mode == StageMode::RoundPodium {
        let sway = if reduced_motion {
            0.0
        } else {
            (elapsed * 0.45).sin() * 0.9
        };
        return DirectedCamera {
            position: Vec3::new(sway, 3.85, 8.8),
            look_at: Vec3::new(0.0, 1.15, -0.8),
            fov_bias: -0.04,
        };
    }

    let tension = (scene.tension_level as f32 / 100.0).clamp(0.0, 1.0);
    let total = scene.seats.len().max(1);
    let focus_idx = scene
        .focus_player_id
        .as_ref()
        .or(scene.current_player_id.as_ref())
        .and_then(|id| scene.seats.iter().position(|s| &s.player_id == id))
        .or_else(|| scene.seats.iter().position(|s| s.is_active));
    let sec_idx = scene
        .secondary_player_id
        .as_ref()
        .and_then(|id| scene.seats.iter().position(|s| &s.player_id == id));

    let focus_x = if follow_active && let Some(idx) = focus_idx {
        let angle = visible_arc_angle(idx, total);
        (angle.sin() * 2.15).clamp(-2.2, 2.2)
    } else {
        0.0
    };

    let base_dist_bonus = if total >= 6 {
        1.4
    } else if total >= 4 {
        0.5
    } else {
        0.0
    };

    match scene.stage_mode {
        StageMode::ActiveHeroGrid => DirectedCamera {
            // Pull closer to showcase the upright foreground hero 3x4 Skyjo grid!
            position: Vec3::new(
                focus_x * 0.20 + breathe_x * 0.5,
                5.35 - tension * 0.35 + breathe_y,
                9.85 - tension * 0.45 + base_dist_bonus * 0.6,
            ),
            look_at: Vec3::new(focus_x * 0.14, 0.85, 0.15),
            fov_bias: -0.03,
        },
        StageMode::EscalationLane => DirectedCamera {
            // Dramatic showcase framing of the active Flip 7 runway + central deck!
            position: Vec3::new(
                focus_x * 0.25 + breathe_x * 0.6,
                5.05 - tension * 0.45 + breathe_y,
                9.65 - tension * 0.55 + base_dist_bonus * 0.6,
            ),
            look_at: Vec3::new(focus_x * 0.16, 0.88, -0.15),
            fov_bias: -0.04,
        },
        StageMode::DuelFocus => {
            let mid_x = match (focus_idx, sec_idx) {
                (Some(a), Some(b)) => {
                    let xa = visible_arc_angle(a, total).sin() * 3.0;
                    let xb = visible_arc_angle(b, total).sin() * 3.0;
                    ((xa + xb) * 0.35).clamp(-2.4, 2.4)
                }
                _ => focus_x * 0.55,
            };
            DirectedCamera {
                position: Vec3::new(
                    mid_x + breathe_x * 0.4,
                    4.65 - tension * 0.3 + breathe_y,
                    9.15 - tension * 0.45,
                ),
                look_at: Vec3::new(mid_x * 0.65, 1.05, -0.85),
                fov_bias: -0.06,
            }
        }
        StageMode::HazardShowdown => DirectedCamera {
            // Buckshot-Roulette-style tense low-angle focus on the deck & active player!
            position: Vec3::new(
                focus_x * 0.45 + breathe_x * 0.3,
                4.25 - tension * 0.25 + breathe_y * 0.5,
                8.55 - tension * 0.45,
            ),
            look_at: Vec3::new(focus_x * 0.32, 0.96, -0.55),
            fov_bias: -0.08,
        },
        StageMode::BiddingStage => DirectedCamera {
            // Crisp wide overview so every player's posture and upright trump pedestal read clearly.
            position: Vec3::new(breathe_x * 0.7, 5.65 + breathe_y, 10.8 + base_dist_bonus),
            look_at: Vec3::new(0.0, 0.95, -0.85),
            fov_bias: 0.0,
        },
        StageMode::TrickArena => DirectedCamera {
            // Tight arena view centering played trick cards & upright trump stand.
            position: Vec3::new(
                focus_x * 0.22 + breathe_x * 0.5,
                5.10 + breathe_y,
                9.55 - tension * 0.35 + base_dist_bonus * 0.6,
            ),
            look_at: Vec3::new(0.0, 0.85, -0.40),
            fov_bias: -0.03,
        },
        StageMode::TableRing | StageMode::RoundPodium => DirectedCamera {
            position: Vec3::new(
                focus_x * 0.42 + breathe_x,
                5.35 - tension * 0.25 + breathe_y,
                10.45 - tension * 0.35 + base_dist_bonus,
            ),
            look_at: Vec3::new(focus_x * 0.26, 0.92, -0.80),
            fov_bias: 0.0,
        },
    }
}

/// Computes an upright **TV-camera-legible** placement for the foreground Hero `3×4` grid
/// (Skyjo `ActiveHeroGrid`) hovering cleanly above the near felt angled toward the couch.
pub fn compute_hero_grid_placement(idx: usize, cols: usize, rows: usize) -> (Vec3, Quat, Vec3) {
    let scale = 1.08_f32;
    let col = idx % cols.max(1);
    let row = idx / cols.max(1);
    let step_x = CARD_WIDTH * scale * 1.18;
    let step_z = CARD_LENGTH * scale * 0.92;
    let x = (col as f32 - (cols as f32 - 1.0) * 0.5) * step_x;
    let r_off = row as f32 - (rows as f32 - 1.0) * 0.5;
    // Slight easel tilt toward the camera at +Z so every number reads crystal-clear from 10 ft!
    let tilt_x = 0.58_f32;
    let base_z = 2.05_f32;
    let base_y = TABLE_SURFACE_Y + 0.84;
    let pos = Vec3::new(
        x,
        base_y - r_off * step_z * tilt_x.sin(),
        base_z + r_off * step_z * tilt_x.cos(),
    );
    let rot = Quat::from_rotation_x(tilt_x);
    (pos, rot, Vec3::splat(scale))
}

/// Computes a dramatic foreground **Escalation Lane** placement (Flip 7 / Vengeance)
/// facing the TV camera upright so every flipped card pops like a game-show board.
pub fn compute_hero_lane_placement(idx: usize, count: usize) -> (Vec3, Quat, Vec3) {
    let n = count.max(1);
    let max_span = 5.4_f32;
    let desired_step = CARD_WIDTH * 1.24;
    let step = if n > 1 {
        desired_step.min(max_span / (n - 1) as f32)
    } else {
        0.0
    };
    let scale = if n > 1 {
        (step / (CARD_WIDTH * 1.08)).clamp(0.72, 1.16)
    } else {
        1.16
    };
    let x = (idx as f32 - (n as f32 - 1.0) * 0.5) * step;
    // Subtle progressive lift & arch height as the player climbs toward 7!
    let arch = (1.0 - ((idx as f32 / n as f32) * 2.0 - 1.0).powi(2)) * 0.08;
    let pos = Vec3::new(x, TABLE_SURFACE_Y + 0.56 + arch, 2.45);
    let rot = Quat::from_rotation_x(0.68);
    (pos, rot, Vec3::splat(scale))
}

/// Computes upright **held fan** card transforms in front of a seated avatar's hands.
/// Face-down cards ALWAYS show their ornate back toward the TV camera (`+Z` / outward),
/// never leaking hidden card faces!
pub fn compute_held_fan_placement(
    pose: &SeatPose,
    idx: usize,
    count: usize,
    total_seats: usize,
    face_up: bool,
) -> (Vec3, Quat, Vec3) {
    let n = count.max(1);
    let t = if n <= 1 {
        0.0
    } else {
        (idx as f32 / (n - 1) as f32) * 2.0 - 1.0
    };
    let base_scale = match total_seats {
        0..=4 => 0.88,
        5..=6 => 0.76,
        _ => 0.64,
    };
    let fan_angle = t * ((n.saturating_sub(1) as f32) * 0.085).min(0.62);
    let lateral = t * ((n.saturating_sub(1) as f32) * 0.14 * base_scale).min(0.86);
    let bow = -(t * t) * 0.11 * base_scale;
    // Lift cards up near the avatar's chest/hands so it visibly reads as *holding* a hand!
    let pos = pose.anchor_pos
        + pose.forward * (0.64 + bow)
        + pose.right * lateral
        + Vec3::Y * (TABLE_SURFACE_Y + 0.36 + idx as f32 * 0.004);
    let rot = if face_up {
        // Showdown reveal: tilt upright facing the TV camera!
        Quat::from_rotation_x(0.95) * Quat::from_rotation_z(-fan_angle * 0.5)
    } else {
        // Active play: face-down upright hand held by the avatar (ornate patterned backs strictly
        // face outward toward the TV camera; local +Y face points back toward the player — zero leaks!).
        // Rotating local -Y (back_cap) by -1.18 around X yields +Z forward (toward camera!).
        Quat::from_rotation_y(pose.yaw - fan_angle) * Quat::from_rotation_x(-1.18)
    };
    (pos, rot, Vec3::splat(base_scale))
}

/// Computes the world-space position & rotation of an upright face-up display card on the table
/// oriented cleanly toward the living-room TV camera (never upside-down!).
pub fn camera_readable_card_rot(tilt_x: f32, face_up: bool) -> Quat {
    if face_up {
        Quat::from_rotation_x(tilt_x)
    } else {
        Quat::from_rotation_x(tilt_x) * Quat::from_rotation_z(PI)
    }
}

/// Resolves diegetic presence offset (lift + gentle pull) for a specific card slot when a player
/// is browsing, holding, or peeking on their phone or during a bot think window.
pub fn presence_card_lift(
    presence: Option<&PlayerPresence>,
    slot_index: usize,
    face_up: bool,
) -> (Vec3, f32) {
    let Some(p) = presence else {
        return (Vec3::ZERO, 1.0);
    };
    match p.activity {
        PresenceActivity::BrowsingHand if p.focused_card_index == Some(slot_index) => {
            (Vec3::Y * 0.14, 1.08)
        }
        PresenceActivity::HoldingCard if p.focused_card_index == Some(slot_index) => {
            (Vec3::Y * 0.28, 1.16)
        }
        PresenceActivity::PeekingCard if p.peeking_slot == Some(slot_index) => {
            let _ = face_up;
            (Vec3::Y * 0.24, 1.12)
        }
        _ => (Vec3::ZERO, 1.0),
    }
}

/// Returns the currently aimed target `(player_id, optional_slot)` across all live presence entries.
pub fn first_aimed_target(
    presence_map: &BTreeMap<PlayerId, PlayerPresence>,
) -> Option<(PlayerId, Option<usize>)> {
    presence_map.values().find_map(|p| {
        if p.activity == PresenceActivity::AimingTarget {
            p.aiming_player_id.clone().map(|pid| (pid, p.aiming_slot))
        } else {
            None
        }
    })
}

/// Upright stand transform for dedicated trump/reference card (e.g. Wizard trump pedestal).
pub fn trump_stand_pose() -> (Vec3, Quat, Vec3) {
    (
        Vec3::new(1.58, TABLE_SURFACE_Y + 0.44 + CARD_HEIGHT * 0.5, -0.58),
        Quat::from_rotation_y(-0.22) * Quat::from_rotation_x(1.12),
        Vec3::splat(1.12),
    )
}

/// Helper to check whether a card should be oriented upright for the TV camera in a given stage.
pub fn should_orient_card_for_tv(mode: StageMode, card: &SceneCard) -> bool {
    card.face_up
        && matches!(
            mode,
            StageMode::ActiveHeroGrid
                | StageMode::EscalationLane
                | StageMode::TrickArena
                | StageMode::BiddingStage
                | StageMode::DuelFocus
                | StageMode::RoundPodium
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_arc_keeps_all_four_seats_on_far_side_of_table() {
        for total in 1..=4 {
            for i in 0..total {
                let a = visible_arc_angle(i, total);
                // cos(a) < 0 means Z < 0 (strictly across the table facing camera!).
                assert!(
                    a.cos() < -0.15,
                    "seat {i}/{total} angle={a:.2} should stay on far visible arc (cos={:.2})",
                    a.cos()
                );
            }
        }
    }

    #[test]
    fn hero_grid_and_escalation_lane_produce_distinct_elevated_positions() {
        let (p0, r0, s0) = compute_hero_grid_placement(0, 4, 3);
        let (p11, _, _) = compute_hero_grid_placement(11, 4, 3);
        assert!(p0.y > TABLE_SURFACE_Y + 0.5);
        assert!(p0.y > p11.y, "top row higher than bottom row");
        assert!(s0.x > 1.0);
        assert_ne!(r0, Quat::IDENTITY);

        let (l0, _, _) = compute_hero_lane_placement(0, 7);
        let (l6, _, _) = compute_hero_lane_placement(6, 7);
        assert!(l6.x > l0.x + 2.0);
    }
}
