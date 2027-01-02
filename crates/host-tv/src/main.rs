use clap::Parser;
use host_tv::WindowedSmokeConfig;
use host_tv::graphics::GraphicsPreference;
use offline_gaming_server::{ServerConfig, spawn_server_thread};
use std::net::IpAddr;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Parser)]
#[command(name = "host-tv", about = "Bevy 3D TV Host for Offline Gaming Arena")]
struct Cli {
    /// TCP port for the LAN web & WebSocket server.
    #[arg(long, default_value_t = 8080)]
    port: u16,

    /// Local IP address to bind.
    #[arg(long, default_value = "0.0.0.0")]
    bind: IpAddr,

    /// Optional custom 4-6 character room code.
    #[arg(long)]
    room_code: Option<String>,

    /// Directory for persisted custom house-rule presets.
    #[arg(long)]
    data_dir: Option<PathBuf>,

    /// Optional directory containing zero-code Visual Packs (defaults to <data_dir>/packs).
    #[arg(long)]
    packs_dir: Option<PathBuf>,

    /// Optional override directory serving built WASM web assets.
    #[arg(long)]
    web_dir: Option<PathBuf>,

    /// Delay between automated bot moves in milliseconds.
    #[arg(long, default_value_t = 700)]
    bot_delay_ms: u64,

    /// Disable local mDNS (.local) advertisement.
    #[arg(long)]
    no_mdns: bool,

    /// Hostname prefix advertised via mDNS when enabled.
    #[arg(long, default_value = "play")]
    mdns_hostname: String,

    /// Graphics quality tier (auto, low, medium, high, solari).
    #[arg(long, value_enum, default_value_t = GraphicsPreference::Auto)]
    graphics: GraphicsPreference,

    /// Run without a window or GPU using Bevy MinimalPlugins.
    #[arg(long)]
    headless: bool,

    /// Watch `packs_dir` for changes and hot-reload Visual Packs automatically.
    #[arg(long)]
    watch_packs: bool,

    /// Optional PNG path to capture a rendered GPU frame from the primary window.
    #[arg(long)]
    screenshot_out: Option<PathBuf>,

    /// Optional frame limit for automated windowed GPU smoke tests.
    #[arg(long)]
    exit_after_frames: Option<u32>,
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,wgpu=warn,naga=warn")),
        )
        .init();

    let cli = Cli::parse();
    let config = ServerConfig {
        bind_addr: cli.bind,
        port: cli.port,
        room_code: cli.room_code,
        data_dir: cli.data_dir,
        packs_dir: cli.packs_dir,
        web_dir: cli.web_dir,
        enable_mdns: !cli.no_mdns,
        mdns_hostname: cli.mdns_hostname,
        bot_delay_ms: cli.bot_delay_ms,
        watch_packs: cli.watch_packs,
    };

    let server = match spawn_server_thread(config) {
        Ok(server) => server,
        Err(err) => {
            tracing::error!("Failed to start embedded game server: {err}");
            return ExitCode::FAILURE;
        }
    };

    if cli.headless {
        host_tv::run_headless(server, cli.graphics);
    } else {
        host_tv::run_windowed(
            server,
            cli.graphics,
            WindowedSmokeConfig {
                screenshot_out: cli.screenshot_out,
                exit_after_frames: cli.exit_after_frames,
            },
        );
    }

    ExitCode::SUCCESS
}
