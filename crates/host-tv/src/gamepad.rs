//! Gamepad detection, live button feedback, and navigation support for the desktop Bevy 3D TV host.

use bevy::prelude::*;

/// Connected controller summary surfaced on the live HUD badge and inside Settings.
#[derive(Resource, Debug, Clone, Default)]
pub struct GamepadStatus {
    pub connected_names: Vec<String>,
    pub pressed_badges: Vec<String>,
    pub last_action_label: Option<String>,
    pub last_press_flash_s: f32,
    pub active_gamepad_mode: bool,
    pub cooldown_s: f32,
}

/// Logical TV UI actions triggered by keyboard shortcuts or gamepad buttons.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TvUiActionMessage {
    NavigateUp,
    NavigateDown,
    NavigateLeft,
    NavigateRight,
    Confirm,
    Back,
    AddBot,
    ToggleRules,
    ToggleSettings,
    CycleGraphics,
    StartOrNext,
    PrevTab,
    NextTab,
}

#[cfg(feature = "gamepad")]
fn button_badge_label(btn: GamepadButton) -> String {
    match btn {
        GamepadButton::South => "[A] Confirm".to_owned(),
        GamepadButton::East => "[B] Back".to_owned(),
        GamepadButton::West => "[X] Add Bot".to_owned(),
        GamepadButton::North => "[Y] Settings".to_owned(),
        GamepadButton::Start => "[START] Start".to_owned(),
        GamepadButton::Select => "[SELECT] GFX".to_owned(),
        GamepadButton::LeftTrigger => "[LB] Prev".to_owned(),
        GamepadButton::RightTrigger => "[RB] Next".to_owned(),
        GamepadButton::LeftTrigger2 => "[LT] Rules".to_owned(),
        GamepadButton::RightTrigger2 => "[RT] Rules".to_owned(),
        GamepadButton::DPadUp => "[UP]".to_owned(),
        GamepadButton::DPadDown => "[DOWN]".to_owned(),
        GamepadButton::DPadLeft => "[LEFT]".to_owned(),
        GamepadButton::DPadRight => "[RIGHT]".to_owned(),
        GamepadButton::LeftThumb => "[L3]".to_owned(),
        GamepadButton::RightThumb => "[R3]".to_owned(),
        GamepadButton::Mode => "[HOME]".to_owned(),
        GamepadButton::C => "[C]".to_owned(),
        GamepadButton::Z => "[Z]".to_owned(),
        GamepadButton::Other(n) => format!("[BTN {n}]"),
    }
}

/// Polls connected gamepads when the `gamepad` feature is enabled.
#[cfg(feature = "gamepad")]
pub fn poll_gamepads(
    time: Res<Time>,
    mut status: ResMut<GamepadStatus>,
    mut conn_events: MessageReader<bevy::input::gamepad::GamepadConnectionEvent>,
    gamepads: Query<(Entity, Option<&Name>, &Gamepad)>,
    mut actions: MessageWriter<TvUiActionMessage>,
) {
    let dt = time.delta_secs();
    let mut dirty_list = false;
    for ev in conn_events.read() {
        dirty_list = true;
        tracing::info!(gamepad = ?ev.gamepad, connection = ?ev.connection, "Gamepad connection changed");
    }

    let names: Vec<String> = gamepads
        .iter()
        .enumerate()
        .map(|(idx, (_entity, name, _pad))| {
            name.map(|n| n.as_str().to_owned())
                .unwrap_or_else(|| format!("Controller {}", idx + 1))
        })
        .collect();
    if dirty_list || names != status.connected_names {
        status.connected_names = names;
        if status.connected_names.is_empty() {
            status.active_gamepad_mode = false;
        }
    }

    status.cooldown_s = (status.cooldown_s - dt).max(0.0);
    status.last_press_flash_s = (status.last_press_flash_s - dt).max(0.0);

    let mut held_badges: Vec<String> = Vec::new();
    let mut any_new_press = false;

    for (_entity, _name, pad) in gamepads.iter() {
        for btn in pad.get_pressed() {
            let lbl = button_badge_label(*btn);
            if !held_badges.contains(&lbl) {
                held_badges.push(lbl);
            }
        }
        for btn in pad.get_just_pressed() {
            any_new_press = true;
            let lbl = button_badge_label(*btn);
            status.last_action_label = Some(lbl);
            status.last_press_flash_s = 1.4;
            status.active_gamepad_mode = true;
        }

        if pad.just_pressed(GamepadButton::South) {
            actions.write(TvUiActionMessage::Confirm);
        } else if pad.just_pressed(GamepadButton::East) {
            actions.write(TvUiActionMessage::Back);
        } else if pad.just_pressed(GamepadButton::West) {
            actions.write(TvUiActionMessage::AddBot);
        } else if pad.just_pressed(GamepadButton::North) {
            actions.write(TvUiActionMessage::ToggleSettings);
        } else if pad.just_pressed(GamepadButton::Start) {
            actions.write(TvUiActionMessage::StartOrNext);
        } else if pad.just_pressed(GamepadButton::Select) {
            actions.write(TvUiActionMessage::CycleGraphics);
        } else if pad.just_pressed(GamepadButton::LeftTrigger) {
            actions.write(TvUiActionMessage::PrevTab);
        } else if pad.just_pressed(GamepadButton::RightTrigger) {
            actions.write(TvUiActionMessage::NextTab);
        } else if pad.just_pressed(GamepadButton::LeftTrigger2)
            || pad.just_pressed(GamepadButton::RightTrigger2)
        {
            actions.write(TvUiActionMessage::ToggleRules);
        }

        let stick_x = pad.get(GamepadAxis::LeftStickX).unwrap_or(0.0);
        let stick_y = pad.get(GamepadAxis::LeftStickY).unwrap_or(0.0);
        let deadzone = 0.55;

        let dir = if pad.just_pressed(GamepadButton::DPadUp) {
            Some((TvUiActionMessage::NavigateUp, "[UP]", 0.32))
        } else if pad.just_pressed(GamepadButton::DPadDown) {
            Some((TvUiActionMessage::NavigateDown, "[DOWN]", 0.32))
        } else if pad.just_pressed(GamepadButton::DPadLeft) {
            Some((TvUiActionMessage::NavigateLeft, "[LEFT]", 0.32))
        } else if pad.just_pressed(GamepadButton::DPadRight) {
            Some((TvUiActionMessage::NavigateRight, "[RIGHT]", 0.32))
        } else if status.cooldown_s <= 0.0 {
            if stick_y > deadzone {
                Some((TvUiActionMessage::NavigateUp, "[L-STICK UP]", 0.18))
            } else if stick_y < -deadzone {
                Some((TvUiActionMessage::NavigateDown, "[L-STICK DOWN]", 0.18))
            } else if stick_x < -deadzone {
                Some((TvUiActionMessage::NavigateLeft, "[L-STICK LEFT]", 0.18))
            } else if stick_x > deadzone {
                Some((TvUiActionMessage::NavigateRight, "[L-STICK RIGHT]", 0.18))
            } else {
                None
            }
        } else {
            None
        };

        if let Some((msg, label, cd)) = dir {
            actions.write(msg);
            status.last_action_label = Some(label.to_owned());
            status.last_press_flash_s = 1.4;
            status.active_gamepad_mode = true;
            status.cooldown_s = cd;
            any_new_press = true;
        }
    }

    if held_badges != status.pressed_badges || any_new_press {
        status.pressed_badges = held_badges;
    }
}

/// No-op fallback when built without the `gamepad` feature.
#[cfg(not(feature = "gamepad"))]
pub fn poll_gamepads() {}
