//! Embedded local-network HTTP, WebSocket, mDNS, QR, preset persistence,
//! sandboxed Visual Pack loading, and authoritative game-room server shared
//! by `host-headless` and `host-tv`.

pub mod http;
pub mod lan;
pub mod mdns;
pub mod packs;
pub mod presets;
pub mod registry;
pub mod room;

pub use lan::render_terminal_qr;
pub use packs::{PackError, PackStore};
pub use registry::{DynGame, DynGameState, GameRegistry};

use mdns::MdnsHandle;
use platform_core::{HostCommand, PlayerId, PlayerPresence, SfxCue, TvSnapshot};
use presets::PresetStore;
use room::{RoomController, RoomInit, generate_room_code};
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::thread::JoinHandle as ThreadJoinHandle;
use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;

/// Runtime configuration for starting the local party server.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub bind_addr: IpAddr,
    pub port: u16,
    pub room_code: Option<String>,
    pub data_dir: Option<PathBuf>,
    pub packs_dir: Option<PathBuf>,
    pub web_dir: Option<PathBuf>,
    pub enable_mdns: bool,
    pub mdns_hostname: String,
    pub bot_delay_ms: u64,
    /// When true, polls `packs_dir` once per second and hot-reloads modified Visual Packs.
    pub watch_packs: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind_addr: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            port: 8080,
            room_code: None,
            data_dir: None,
            packs_dir: None,
            web_dir: None,
            enable_mdns: true,
            mdns_hostname: "play".to_owned(),
            bot_delay_ms: 700,
            watch_packs: false,
        }
    }
}

/// Errors returned when starting the server fails.
#[derive(Debug, Error)]
pub enum ServerError {
    #[error("failed to bind TCP listener on {addr}: {source}")]
    Bind {
        addr: SocketAddr,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to read bound socket address: {0}")]
    LocalAddr(#[source] std::io::Error),
    #[error("failed to spawn server runtime thread: {0}")]
    ThreadSpawn(#[source] std::io::Error),
    #[error("failed to initialize tokio runtime: {0}")]
    RuntimeInit(#[source] std::io::Error),
    #[error("server thread exited before finishing startup")]
    StartupAborted,
}

/// Async handle to a running server instance.
pub struct ServerHandle {
    pub bound_addr: SocketAddr,
    pub host_urls: Vec<String>,
    pub mdns_url: Option<String>,
    pub primary_join_url: String,
    pub qr_svg: String,
    pub tv_rx: watch::Receiver<TvSnapshot>,
    pub presence_rx: watch::Receiver<BTreeMap<PlayerId, PlayerPresence>>,
    pub sfx_rx: broadcast::Receiver<SfxCue>,
    pub host_cmd_tx: mpsc::UnboundedSender<HostCommand>,
    pub packs: PackStore,
    pub avatar_photos: room::AvatarPhotoMap,
    shutdown_tx: watch::Sender<bool>,
    server_task: JoinHandle<()>,
    bot_task: JoinHandle<()>,
    host_cmd_task: JoinHandle<()>,
    pack_watch_task: Option<JoinHandle<()>>,
    mdns_handle: Option<MdnsHandle>,
}

impl ServerHandle {
    /// Gracefully stops the HTTP listener, bot loop, host command loop, pack watcher, and mDNS beacon.
    pub async fn shutdown(self) {
        let _ = self.shutdown_tx.send(true);
        drop(self.host_cmd_tx);
        let _ = self.server_task.await;
        let _ = self.bot_task.await;
        let _ = self.host_cmd_task.await;
        if let Some(pack_watch_task) = self.pack_watch_task {
            let _ = pack_watch_task.await;
        }
        if let Some(mdns_handle) = self.mdns_handle {
            mdns_handle.shutdown();
        }
    }
}

/// Sync-friendly wrapper running the Tokio runtime on a dedicated OS thread
/// (for Bevy `host-tv` and future mobile FFI hosts).
pub struct ThreadedServer {
    pub bound_addr: SocketAddr,
    pub host_urls: Vec<String>,
    pub mdns_url: Option<String>,
    pub primary_join_url: String,
    pub qr_svg: String,
    tv_rx: watch::Receiver<TvSnapshot>,
    presence_rx: watch::Receiver<BTreeMap<PlayerId, PlayerPresence>>,
    sfx_rx: broadcast::Receiver<SfxCue>,
    host_cmd_tx: mpsc::UnboundedSender<HostCommand>,
    packs: PackStore,
    avatar_photos: room::AvatarPhotoMap,
    shutdown_tx: Option<oneshot::Sender<()>>,
    thread: Option<ThreadJoinHandle<()>>,
}

impl ThreadedServer {
    /// Returns a cloned copy of the latest [`TvSnapshot`].
    pub fn current_tv_snapshot(&self) -> TvSnapshot {
        self.tv_rx.borrow().clone()
    }

    /// Returns a fresh [`TvSnapshot`] only if it changed since the previous poll.
    pub fn try_latest_tv_snapshot(&mut self) -> Option<TvSnapshot> {
        match self.tv_rx.has_changed() {
            Ok(true) => Some(self.tv_rx.borrow_and_update().clone()),
            _ => None,
        }
    }

    /// Returns a fresh ephemeral diegetic presence map only if it changed since the previous poll.
    pub fn try_latest_presence(&mut self) -> Option<BTreeMap<PlayerId, PlayerPresence>> {
        match self.presence_rx.has_changed() {
            Ok(true) => Some(self.presence_rx.borrow_and_update().clone()),
            _ => None,
        }
    }

    /// Pops the next queued [`SfxCue`] without blocking, skipping lagged events if needed.
    pub fn try_recv_sfx(&mut self) -> Option<SfxCue> {
        loop {
            match self.sfx_rx.try_recv() {
                Ok(cue) => return Some(cue),
                Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
                Err(_) => return None,
            }
        }
    }

    /// Reads an asset file (e.g. `"cards/rank_0.png"`) directly from an installed Visual Pack.
    pub fn read_pack_asset(&self, pack_id: &str, rel_path: &str) -> Option<Vec<u8>> {
        self.packs.read_asset(pack_id, rel_path).map(|(b, _)| b)
    }

    /// Reads a player's uploaded avatar selfie photo directly from in-memory room storage.
    pub fn read_avatar_photo(
        &self,
        player_id: &platform_core::PlayerId,
    ) -> Option<(Vec<u8>, &'static str)> {
        let map = self.avatar_photos.read().unwrap_or_else(|p| p.into_inner());
        map.get(player_id)
            .map(|p| (p.bytes.clone(), p.content_type))
    }

    /// Submits a privileged [`HostCommand`] from the local TV UI into the room server.
    pub fn send_host_command(&self, cmd: HostCommand) -> Result<(), String> {
        self.host_cmd_tx
            .send(cmd)
            .map_err(|err| format!("server command channel closed: {err}"))
    }

    /// Signals shutdown and waits for the background server thread to exit cleanly.
    pub fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for ThreadedServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn resolve_packs_dir(config: &ServerConfig) -> Option<PathBuf> {
    if let Some(dir) = &config.packs_dir {
        return Some(dir.clone());
    }
    if let Some(data_dir) = &config.data_dir {
        return Some(data_dir.join("packs"));
    }
    directories::ProjectDirs::from("dev", "offlinegaming", "offline-gaming")
        .map(|dirs| dirs.config_dir().join("packs"))
}

/// Starts the embedded HTTP/WS server on the current Tokio runtime.
pub async fn start_server(config: ServerConfig) -> Result<ServerHandle, ServerError> {
    let bind_target = SocketAddr::new(config.bind_addr, config.port);
    let listener = TcpListener::bind(bind_target)
        .await
        .map_err(|source| ServerError::Bind {
            addr: bind_target,
            source,
        })?;
    let bound_addr = listener.local_addr().map_err(ServerError::LocalAddr)?;
    let room_code = generate_room_code(config.room_code.as_deref());

    let (host_urls, primary_lan_ip) = lan::build_host_urls(config.bind_addr, bound_addr.port());
    let primary_join_url = host_urls
        .first()
        .cloned()
        .unwrap_or_else(|| format!("http://127.0.0.1:{}", bound_addr.port()));

    let mdns_handle = if config.enable_mdns {
        let hostname = lan::sanitize_mdns_hostname(&config.mdns_hostname);
        primary_lan_ip.and_then(|ip| {
            mdns::register_mdns(&hostname, ip, bound_addr.port(), room_code.as_str())
        })
    } else {
        None
    };
    let mdns_url = mdns_handle.as_ref().map(|h| h.url.clone());

    let qr_svg = lan::render_qr_svg(&primary_join_url);
    let registry = GameRegistry::default_catalog();
    let catalog = registry.descriptors();
    let packs_dir = resolve_packs_dir(&config);
    let packs = PackStore::load(packs_dir.clone(), &catalog);
    let presets = PresetStore::load(config.data_dir);

    let (room, tv_rx, sfx_rx) = RoomController::new(RoomInit {
        room_code,
        host_urls: host_urls.clone(),
        mdns_url: mdns_url.clone(),
        primary_join_url: primary_join_url.clone(),
        qr_svg: qr_svg.clone(),
        registry,
        presets,
        packs: packs.clone(),
        bot_delay_ms: config.bot_delay_ms,
    });
    let presence_rx = room.subscribe_presence();

    let avatar_photos = room.avatar_photos_handle();
    let router = http::build_router(room.clone(), config.web_dir);
    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
    let (host_cmd_tx, mut host_cmd_rx) = mpsc::unbounded_channel::<HostCommand>();

    let server_task = tokio::spawn(async move {
        let serve = axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(async move {
            while !*shutdown_rx.borrow() {
                if shutdown_rx.changed().await.is_err() {
                    break;
                }
            }
        });
        if let Err(err) = serve.await {
            tracing::error!(error = %err, "HTTP server exited with error");
        }
    });

    let bot_room = room.clone();
    let bot_shutdown = shutdown_tx.subscribe();
    let bot_task = tokio::spawn(async move {
        bot_room.run_bot_loop(bot_shutdown).await;
    });

    let pack_watch_task = if config.watch_packs {
        packs_dir.map(|watch_dir| {
            let watch_room = room.clone();
            let mut watch_shutdown = shutdown_tx.subscribe();
            tracing::info!(dir = %watch_dir.display(), "Watching visual packs directory for live reloads");
            tokio::spawn(async move {
                let mut last_fp = packs::compute_dir_fingerprint(&watch_dir);
                loop {
                    tokio::select! {
                        _ = watch_shutdown.changed() => {
                            if *watch_shutdown.borrow() {
                                break;
                            }
                        }
                        _ = tokio::time::sleep(std::time::Duration::from_millis(1000)) => {
                            let next_fp = packs::compute_dir_fingerprint(&watch_dir);
                            if next_fp != last_fp {
                                last_fp = next_fp;
                                match watch_room.reload_visual_packs_http() {
                                    Ok(_) => {
                                        tracing::info!("Detected visual pack change on disk; reloaded packs");
                                    }
                                    Err(err) => {
                                        tracing::warn!(error = %err, "Failed to reload visual packs after disk change");
                                    }
                                }
                            }
                        }
                    }
                }
            })
        })
    } else {
        None
    };

    let cmd_room = room;
    let mut cmd_shutdown = shutdown_tx.subscribe();
    let host_cmd_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = cmd_shutdown.changed() => {
                    if *cmd_shutdown.borrow() {
                        break;
                    }
                }
                maybe_cmd = host_cmd_rx.recv() => {
                    match maybe_cmd {
                        Some(cmd) => cmd_room.handle_host_command(cmd),
                        None => break,
                    }
                }
            }
        }
    });

    Ok(ServerHandle {
        bound_addr,
        host_urls,
        mdns_url,
        primary_join_url,
        qr_svg,
        tv_rx,
        presence_rx,
        sfx_rx,
        host_cmd_tx,
        packs,
        avatar_photos,
        shutdown_tx,
        server_task,
        bot_task,
        host_cmd_task,
        pack_watch_task,
        mdns_handle,
    })
}

/// Spawns the server on a dedicated OS thread with its own Tokio runtime.
pub fn spawn_server_thread(config: ServerConfig) -> Result<ThreadedServer, ServerError> {
    let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel(1);
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

    let thread = std::thread::Builder::new()
        .name("offline-gaming-server".to_owned())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(err) => {
                    let _ = ready_tx.send(Err(ServerError::RuntimeInit(err)));
                    return;
                }
            };

            runtime.block_on(async move {
                let handle = match start_server(config).await {
                    Ok(h) => h,
                    Err(err) => {
                        let _ = ready_tx.send(Err(err));
                        return;
                    }
                };

                let init_msg = ThreadedStartup {
                    bound_addr: handle.bound_addr,
                    host_urls: handle.host_urls.clone(),
                    mdns_url: handle.mdns_url.clone(),
                    primary_join_url: handle.primary_join_url.clone(),
                    qr_svg: handle.qr_svg.clone(),
                    tv_rx: handle.tv_rx.clone(),
                    presence_rx: handle.presence_rx.clone(),
                    sfx_rx: handle.sfx_rx.resubscribe(),
                    host_cmd_tx: handle.host_cmd_tx.clone(),
                    packs: handle.packs.clone(),
                    avatar_photos: handle.avatar_photos.clone(),
                };

                if ready_tx.send(Ok(init_msg)).is_err() {
                    handle.shutdown().await;
                    return;
                }

                let _ = shutdown_rx.await;
                handle.shutdown().await;
            });
        })
        .map_err(ServerError::ThreadSpawn)?;

    let startup = ready_rx.recv().map_err(|_| ServerError::StartupAborted)??;

    Ok(ThreadedServer {
        bound_addr: startup.bound_addr,
        host_urls: startup.host_urls,
        mdns_url: startup.mdns_url,
        primary_join_url: startup.primary_join_url,
        qr_svg: startup.qr_svg,
        tv_rx: startup.tv_rx,
        presence_rx: startup.presence_rx,
        sfx_rx: startup.sfx_rx,
        host_cmd_tx: startup.host_cmd_tx,
        packs: startup.packs,
        avatar_photos: startup.avatar_photos,
        shutdown_tx: Some(shutdown_tx),
        thread: Some(thread),
    })
}

struct ThreadedStartup {
    bound_addr: SocketAddr,
    host_urls: Vec<String>,
    mdns_url: Option<String>,
    primary_join_url: String,
    qr_svg: String,
    tv_rx: watch::Receiver<TvSnapshot>,
    presence_rx: watch::Receiver<BTreeMap<PlayerId, PlayerPresence>>,
    sfx_rx: broadcast::Receiver<SfxCue>,
    host_cmd_tx: mpsc::UnboundedSender<HostCommand>,
    packs: PackStore,
    avatar_photos: room::AvatarPhotoMap,
}
