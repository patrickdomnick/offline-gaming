//! Bevy 3D TV Host for Offline Gaming Arena.
//!
//! Embeds `offline-gaming-server` in-process, renders a vibrant data-driven PlayLink
//! game-show studio scene driven by [`platform_core::TableSceneSpec`] with adaptive
//! graphics tiers (`Low`, `Medium`, `High`, and optional `SolariPathTracing`), live
//! Visual Pack theming/textures, and a game-agnostic lobby/HUD overlay with a pure-Rust QR texture.

pub mod audio;
pub mod avatars;
pub mod bridge;
pub mod choreography;
pub mod director;
pub mod gamepad;
pub mod graphics;
pub mod qr;
pub mod scene;
pub mod settings;
pub mod textures;
pub mod themes;
pub mod ui;
pub mod vfx;

use bevy::app::ScheduleRunnerPlugin;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bridge::{LatestPresenceState, LatestTvState, ServerBridge, SfxCueMessage, poll_server_state};
use graphics::{
    GraphicsPreference, GraphicsSettings, add_optional_solari_plugins, probe_render_capabilities,
};
use offline_gaming_server::ThreadedServer;
use qr::QrTextureCache;
use scene::{
    CardMaterialCache, StudioThemeState, animate_studio_entities, setup_studio_scene,
    sync_graphics_tier, sync_studio_theme, sync_table_entities, update_studio_camera,
};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ui::{
    TvUiState, handle_gamepad_ui_actions, handle_tv_shortcuts, setup_tv_ui, sync_tv_controller_ui,
    sync_tv_hud_ui, sync_tv_lobby_extras_ui, sync_tv_lobby_main_ui, sync_tv_podium_ui,
    sync_tv_rules_drawer_ui, sync_tv_settings_ui, sync_tv_top_bar_ui,
};

/// Optional automated smoke-capture configuration for GPU E2E runs.
#[derive(Debug, Clone, Default)]
pub struct WindowedSmokeConfig {
    /// Save a PNG screenshot of the primary window after `exit_after_frames` (or 30) frames.
    pub screenshot_out: Option<PathBuf>,
    /// Exit cleanly after rendering this many Update frames.
    pub exit_after_frames: Option<u32>,
}

#[derive(Resource, Debug)]
struct SmokeCaptureState {
    screenshot_out: Option<PathBuf>,
    exit_after_frames: Option<u32>,
    frames: u32,
    capture_started: bool,
    screenshot_saved: Arc<AtomicBool>,
}

fn smoke_capture_system(
    mut commands: Commands,
    mut state: ResMut<SmokeCaptureState>,
    mut exit: MessageWriter<AppExit>,
) {
    state.frames = state.frames.saturating_add(1);
    let capture_at = state.exit_after_frames.unwrap_or(30).max(2);

    if let Some(out_path) = state.screenshot_out.clone()
        && !state.capture_started
        && state.frames >= capture_at
    {
        if let Some(parent) = out_path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        state.capture_started = true;
        let saved_flag = state.screenshot_saved.clone();
        let mut disk_saver = save_to_disk(out_path.clone());
        commands.spawn(Screenshot::primary_window()).observe(
            move |event: On<ScreenshotCaptured>| {
                disk_saver(event);
                tracing::info!(path = %out_path.display(), "Saved host-tv GPU screenshot");
                saved_flag.store(true, Ordering::Relaxed);
            },
        );
        return;
    }

    if let Some(limit) = state.exit_after_frames {
        let can_exit = if state.screenshot_out.is_some() {
            state.screenshot_saved.load(Ordering::Relaxed)
                || state.frames >= limit.saturating_add(120)
        } else {
            state.frames >= limit
        };
        if can_exit {
            tracing::info!(
                frames = state.frames,
                "Smoke exit limit reached; exiting host-tv"
            );
            exit.write(AppExit::Success);
        }
    }
}

/// Flag flipped by the Ctrl+C listener so headless Bevy apps terminate cleanly.
#[derive(Resource, Clone)]
pub struct ShutdownSignal(pub Arc<AtomicBool>);

fn check_shutdown_signal(signal: Res<ShutdownSignal>, mut exit: MessageWriter<AppExit>) {
    if signal.0.load(Ordering::Relaxed) {
        tracing::info!("Shutdown signal received; exiting host-tv");
        exit.write(AppExit::Success);
    }
}

/// Logs SFX cues when the optional `desktop-audio` feature isn't wired to audio assets yet.
fn handle_sfx_cues(mut reader: MessageReader<SfxCueMessage>) {
    for SfxCueMessage(cue) in reader.read() {
        tracing::debug!(?cue, "TV SFX cue");
    }
}

/// Builds and runs the headless Bevy `MinimalPlugins` app (zero window, zero GPU).
pub fn run_headless(server: ThreadedServer, graphics_pref: GraphicsPreference) {
    let initial_snapshot = server.current_tv_snapshot();
    tracing::info!(
        bound_addr = %server.bound_addr,
        primary_join_url = %server.primary_join_url,
        mdns_url = server.mdns_url.as_deref().unwrap_or("disabled"),
        room_code = %initial_snapshot.room.room_code,
        "Running host-tv in headless ECS mode"
    );

    let stop_flag = Arc::new(AtomicBool::new(false));
    spawn_ctrl_c_watcher(stop_flag.clone());

    let mut app = App::new();
    app.add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(Duration::from_millis(50))));
    app.add_message::<SfxCueMessage>();
    app.insert_resource(ShutdownSignal(stop_flag));
    app.insert_resource(GraphicsSettings::new(graphics_pref));
    app.init_resource::<StudioThemeState>();
    app.insert_resource(LatestTvState::from_snapshot(initial_snapshot));
    app.init_resource::<LatestPresenceState>();
    app.insert_resource(ServerBridge::new(server));
    app.add_systems(
        Update,
        (
            check_shutdown_signal,
            poll_server_state,
            sync_studio_theme.after(poll_server_state),
            sync_table_entities.after(poll_server_state),
            handle_sfx_cues.after(poll_server_state),
        ),
    );
    app.run();

    if let Some(mut bridge) = app.world_mut().get_resource_mut::<ServerBridge>() {
        bridge.shutdown();
    }
}

/// Builds and runs the full 3D PlayLink TV Host Bevy application.
pub fn run_windowed(
    server: ThreadedServer,
    graphics_pref: GraphicsPreference,
    smoke: WindowedSmokeConfig,
) {
    let initial_snapshot = server.current_tv_snapshot();
    let room_code = initial_snapshot.room.room_code.clone();
    let bound_addr = server.bound_addr;
    tracing::info!(
        bound_addr = %bound_addr,
        primary_join_url = %server.primary_join_url,
        mdns_url = server.mdns_url.as_deref().unwrap_or("disabled"),
        room_code = %room_code,
        "Starting Bevy 3D TV Studio host"
    );

    let ready_host = match bound_addr.ip() {
        std::net::IpAddr::V4(ip) if ip.is_unspecified() => "127.0.0.1".to_owned(),
        std::net::IpAddr::V6(ip) if ip.is_unspecified() => "[::1]".to_owned(),
        std::net::IpAddr::V4(ip) => ip.to_string(),
        std::net::IpAddr::V6(ip) => format!("[{ip}]"),
    };
    println!(
        "READY http://{ready_host}:{} room={room_code}",
        bound_addr.port()
    );
    let _ = std::io::stdout().flush();

    let stop_flag = Arc::new(AtomicBool::new(false));
    spawn_ctrl_c_watcher(stop_flag.clone());

    let mut app = App::new();
    let default_plugins = DefaultPlugins
        .set(WindowPlugin {
            primary_window: Some(Window {
                title: "Offline Gaming Arena".to_owned(),
                resolution: bevy::window::WindowResolution::new(1280, 720),
                resizable: true,
                ..default()
            }),
            ..default()
        })
        .disable::<bevy::log::LogPlugin>();

    app.add_plugins(default_plugins);
    add_optional_solari_plugins(&mut app, graphics_pref);

    app.add_message::<SfxCueMessage>();
    app.add_message::<gamepad::TvUiActionMessage>();
    app.insert_resource(ShutdownSignal(stop_flag));
    app.insert_resource(GraphicsSettings::new(graphics_pref));
    app.insert_resource(settings::HostSettings::load());
    app.init_resource::<gamepad::GamepadStatus>();
    app.init_resource::<StudioThemeState>();
    app.init_resource::<CardMaterialCache>();
    app.init_resource::<avatars::AvatarPortraitCache>();
    app.init_resource::<choreography::ChoreographyState>();
    app.insert_resource(LatestTvState::from_snapshot(initial_snapshot));
    app.init_resource::<LatestPresenceState>();
    app.insert_resource(ServerBridge::new(server));
    app.init_resource::<QrTextureCache>();
    app.init_resource::<TvUiState>();

    audio::register_audio(&mut app);

    app.add_systems(
        Startup,
        (setup_studio_scene, setup_tv_ui, vfx::setup_studio_vfx),
    );
    app.add_systems(
        Update,
        (
            check_shutdown_signal,
            gamepad::poll_gamepads,
            handle_tv_shortcuts,
            handle_gamepad_ui_actions.after(gamepad::poll_gamepads),
            sync_graphics_tier.after(handle_tv_shortcuts),
            poll_server_state,
            sync_studio_theme.after(poll_server_state),
            sync_table_entities.after(poll_server_state),
            choreography::drive_card_choreography
                .after(poll_server_state)
                .after(sync_table_entities),
            choreography::animate_flying_cards.after(choreography::drive_card_choreography),
            vfx::spawn_sfx_vfx_bursts.after(poll_server_state),
            vfx::animate_studio_vfx.after(vfx::spawn_sfx_vfx_bursts),
            animate_studio_entities
                .after(sync_table_entities)
                .after(sync_studio_theme)
                .after(choreography::drive_card_choreography),
            update_studio_camera
                .after(sync_table_entities)
                .after(choreography::drive_card_choreography),
        ),
    );
    app.add_systems(
        Update,
        (
            sync_tv_top_bar_ui
                .after(poll_server_state)
                .after(sync_graphics_tier),
            sync_tv_rules_drawer_ui.after(poll_server_state),
            sync_tv_settings_ui
                .after(handle_tv_shortcuts)
                .after(handle_gamepad_ui_actions),
            sync_tv_controller_ui
                .after(gamepad::poll_gamepads)
                .after(sync_graphics_tier),
            sync_tv_lobby_main_ui.after(poll_server_state),
            sync_tv_lobby_extras_ui.after(poll_server_state),
            sync_tv_hud_ui.after(poll_server_state),
            sync_tv_podium_ui.after(poll_server_state),
            #[cfg(not(feature = "desktop-audio"))]
            handle_sfx_cues.after(poll_server_state),
        ),
    );

    if smoke.screenshot_out.is_some() || smoke.exit_after_frames.is_some() {
        app.insert_resource(SmokeCaptureState {
            screenshot_out: smoke.screenshot_out,
            exit_after_frames: smoke.exit_after_frames,
            frames: 0,
            capture_started: false,
            screenshot_saved: Arc::new(AtomicBool::new(false)),
        });
        app.add_systems(Update, smoke_capture_system);
    }

    // Probe actual GPU adapter & Solari RT capabilities inside Plugin::finish
    // (after RenderPlugin::finish has inserted RenderAdapterInfo & RenderDevice).
    app.add_plugins(GpuProbePlugin);

    app.run();

    if let Some(mut bridge) = app.world_mut().get_resource_mut::<ServerBridge>() {
        bridge.shutdown();
    }
}

struct GpuProbePlugin;

impl Plugin for GpuProbePlugin {
    fn build(&self, _app: &mut App) {}

    fn finish(&self, app: &mut App) {
        probe_render_capabilities(app);
    }
}

fn spawn_ctrl_c_watcher(stop_flag: Arc<AtomicBool>) {
    let _ = std::thread::Builder::new()
        .name("host-tv-ctrlc".to_owned())
        .spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                tracing::warn!("Could not start Ctrl+C watcher runtime");
                return;
            };
            rt.block_on(async move {
                if tokio::signal::ctrl_c().await.is_ok() {
                    stop_flag.store(true, Ordering::Relaxed);
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use offline_gaming_server::{ServerConfig, spawn_server_thread};
    use std::net::{IpAddr, Ipv4Addr};

    /// Regression test preventing Bevy ECS `error[B0001]` query-aliasing panics across
    /// all `Update` systems registered by `run_windowed` without requiring a GPU or window.
    #[test]
    fn windowed_update_systems_validate_without_query_conflicts() {
        let server = spawn_server_thread(ServerConfig {
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 0,
            enable_mdns: false,
            ..ServerConfig::default()
        })
        .expect("spawn ephemeral server");
        let initial_snapshot = server.current_tv_snapshot();

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_message::<SfxCueMessage>();
        app.add_message::<gamepad::TvUiActionMessage>();
        app.insert_resource(ShutdownSignal(Arc::new(AtomicBool::new(false))));
        app.init_resource::<ButtonInput<KeyCode>>();
        app.init_resource::<Assets<Image>>();
        app.init_resource::<Assets<Mesh>>();
        app.init_resource::<Assets<StandardMaterial>>();
        app.insert_resource(GraphicsSettings::new(GraphicsPreference::High));
        app.init_resource::<settings::HostSettings>();
        app.init_resource::<gamepad::GamepadStatus>();
        app.init_resource::<StudioThemeState>();
        app.init_resource::<CardMaterialCache>();
        app.init_resource::<avatars::AvatarPortraitCache>();
        app.init_resource::<choreography::ChoreographyState>();
        app.insert_resource(LatestTvState::from_snapshot(initial_snapshot));
        app.init_resource::<LatestPresenceState>();
        app.insert_resource(ServerBridge::new(server));
        app.init_resource::<QrTextureCache>();
        app.init_resource::<TvUiState>();

        app.add_systems(
            Update,
            (
                check_shutdown_signal,
                gamepad::poll_gamepads,
                handle_tv_shortcuts,
                handle_gamepad_ui_actions.after(gamepad::poll_gamepads),
                sync_graphics_tier.after(handle_tv_shortcuts),
                poll_server_state,
                sync_studio_theme.after(poll_server_state),
                sync_table_entities.after(poll_server_state),
                choreography::drive_card_choreography
                    .after(poll_server_state)
                    .after(sync_table_entities),
                choreography::animate_flying_cards.after(choreography::drive_card_choreography),
                vfx::spawn_sfx_vfx_bursts.after(poll_server_state),
                vfx::animate_studio_vfx.after(vfx::spawn_sfx_vfx_bursts),
                animate_studio_entities
                    .after(sync_table_entities)
                    .after(sync_studio_theme)
                    .after(choreography::drive_card_choreography),
                update_studio_camera
                    .after(sync_table_entities)
                    .after(choreography::drive_card_choreography),
            ),
        );
        app.add_systems(
            Update,
            (
                sync_tv_top_bar_ui
                    .after(poll_server_state)
                    .after(sync_graphics_tier),
                sync_tv_rules_drawer_ui.after(poll_server_state),
                sync_tv_settings_ui
                    .after(handle_tv_shortcuts)
                    .after(handle_gamepad_ui_actions),
                sync_tv_controller_ui
                    .after(gamepad::poll_gamepads)
                    .after(sync_graphics_tier),
                sync_tv_lobby_main_ui.after(poll_server_state),
                sync_tv_lobby_extras_ui.after(poll_server_state),
                sync_tv_hud_ui.after(poll_server_state),
                sync_tv_podium_ui.after(poll_server_state),
                handle_sfx_cues.after(poll_server_state),
            ),
        );

        app.update();

        if let Some(mut bridge) = app.world_mut().get_resource_mut::<ServerBridge>() {
            bridge.shutdown();
        }
    }
}
