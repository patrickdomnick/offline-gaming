use clap::Parser;
use offline_gaming_server::{ServerConfig, render_terminal_qr, start_server};
use std::io::Write;
use std::net::IpAddr;
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;

#[derive(Debug, Parser)]
#[command(
    name = "host-headless",
    about = "Headless LAN party-game server for Offline Gaming (phones + /tv browser)"
)]
struct Args {
    /// TCP port to listen on (0 selects an ephemeral port).
    #[arg(long, default_value_t = 8080)]
    port: u16,

    /// Network interface IP to bind to.
    #[arg(long, default_value = "0.0.0.0")]
    bind: IpAddr,

    /// Optional custom room code (defaults to 4 random uppercase letters).
    #[arg(long)]
    room_code: Option<String>,

    /// Optional directory for persistent presets.json storage.
    #[arg(long)]
    data_dir: Option<PathBuf>,

    /// Optional directory containing zero-code Visual Packs (defaults to <data_dir>/packs).
    #[arg(long)]
    packs_dir: Option<PathBuf>,

    /// Optional runtime directory overriding the embedded web-dist bundle.
    #[arg(long)]
    web_dir: Option<PathBuf>,

    /// Delay in milliseconds between bot actions.
    #[arg(long, default_value_t = 700)]
    bot_delay_ms: u64,

    /// Disable mDNS (.local) discovery advertisement.
    #[arg(long)]
    no_mdns: bool,

    /// Hostname label advertised via mDNS (e.g. "play" -> play.local).
    #[arg(long, default_value = "play")]
    mdns_hostname: String,

    /// Print a Unicode QR code for the primary join URL in the terminal banner.
    #[arg(long)]
    print_qr: bool,

    /// Watch `packs_dir` for changes and hot-reload Visual Packs automatically.
    #[arg(long)]
    watch_packs: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let args = Args::parse();
    let config = ServerConfig {
        bind_addr: args.bind,
        port: args.port,
        room_code: args.room_code,
        data_dir: args.data_dir,
        packs_dir: args.packs_dir,
        web_dir: args.web_dir,
        enable_mdns: !args.no_mdns,
        mdns_hostname: args.mdns_hostname,
        bot_delay_ms: args.bot_delay_ms,
        watch_packs: args.watch_packs,
    };

    let handle = start_server(config).await?;
    let room_code = handle.tv_rx.borrow().room.room_code.clone();

    println!("Offline Gaming Headless Server");
    println!("  Room Code : {room_code}");
    for url in &handle.host_urls {
        println!("  LAN URL   : {url}");
    }
    if let Some(mdns_url) = &handle.mdns_url {
        println!("  mDNS URL  : {mdns_url}");
    }
    println!("  TV Stage  : {}/tv", handle.primary_join_url);
    if args.print_qr {
        println!();
        println!("{}", render_terminal_qr(&handle.primary_join_url));
        println!();
    }

    let ready_host = match handle.bound_addr.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => "127.0.0.1".to_owned(),
        IpAddr::V6(ip) if ip.is_unspecified() => "[::1]".to_owned(),
        IpAddr::V4(ip) => ip.to_string(),
        IpAddr::V6(ip) => format!("[{ip}]"),
    };
    println!(
        "READY http://{ready_host}:{} room={room_code}",
        handle.bound_addr.port()
    );
    let _ = std::io::stdout().flush();

    wait_for_shutdown_signal().await;
    tracing::info!("Shutting down server...");
    handle.shutdown().await;
    Ok(())
}

#[cfg(unix)]
async fn wait_for_shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};

    let mut sigterm = signal(SignalKind::terminate()).expect("failed to install SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = sigterm.recv() => {}
    }
}

#[cfg(not(unix))]
async fn wait_for_shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
