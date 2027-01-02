//! Bevy 3D TV Host for Offline Gaming Arena.
//!
//! Embeds `offline-gaming-server` in-process, renders a vibrant data-driven PlayLink
//! game-show studio scene driven by [`platform_core::TableSceneSpec`] with adaptive
//! graphics tiers (`Low`, `Medium`, `High`, and optional `SolariPathTracing`), live
//! Visual Pack theming/textures, and a game-agnostic lobby/HUD overlay with a pure-Rust QR texture.

pub mod bridge;
pub mod graphics;
pub mod qr;
pub mod scene;
pub mod ui;

use bevy::app::ScheduleRunnerPlugin;
use bevy::prelude::*;
use bridge::{LatestTvState, ServerBridge, SfxCueMessage, poll_server_state};
use graphics::{
    GraphicsPreference, GraphicsSettings, add_optional_solari_plugins, probe_render_capabilities,
};
use offline_gaming_server::ThreadedServer;
use qr::QrTextureCache;
use scene::{
    CardMaterialCache, StudioThemeState, animate_studio_entities, setup_studio_scene,
    sync_graphics_tier, sync_studio_theme, sync_table_entities,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ui::{TvUiState, handle_tv_shortcuts, setup_tv_ui, sync_tv_ui};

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
pub fn run_windowed(server: ThreadedServer, graphics_pref: GraphicsPreference) {
    let initial_snapshot = server.current_tv_snapshot();
    tracing::info!(
        bound_addr = %server.bound_addr,
        primary_join_url = %server.primary_join_url,
        mdns_url = server.mdns_url.as_deref().unwrap_or("disabled"),
        room_code = %initial_snapshot.room.room_code,
        "Starting Bevy 3D TV Studio host"
    );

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
    app.insert_resource(GraphicsSettings::new(graphics_pref));
    app.init_resource::<StudioThemeState>();
    app.init_resource::<CardMaterialCache>();
    app.insert_resource(LatestTvState::from_snapshot(initial_snapshot));
    app.insert_resource(ServerBridge::new(server));
    app.init_resource::<QrTextureCache>();
    app.init_resource::<TvUiState>();

    app.add_systems(Startup, (setup_studio_scene, setup_tv_ui));
    app.add_systems(
        Update,
        (
            handle_tv_shortcuts,
            sync_graphics_tier.after(handle_tv_shortcuts),
            poll_server_state,
            sync_studio_theme.after(poll_server_state),
            sync_table_entities.after(poll_server_state),
            animate_studio_entities
                .after(sync_table_entities)
                .after(sync_studio_theme),
            sync_tv_ui
                .after(poll_server_state)
                .after(sync_graphics_tier),
            handle_sfx_cues.after(poll_server_state),
        ),
    );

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
