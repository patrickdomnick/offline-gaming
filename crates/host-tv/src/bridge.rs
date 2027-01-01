use bevy::prelude::{Message, MessageWriter, ResMut, Resource};
use game_cabo::CaboTvView;
use offline_gaming_server::ThreadedServer;
use platform_core::{HostCommand, SfxCue, TvSnapshot};

/// Bevy resource holding the in-process threaded game server when running live.
#[derive(Resource, Default)]
pub struct ServerBridge {
    server: Option<ThreadedServer>,
}

impl ServerBridge {
    pub fn new(server: ThreadedServer) -> Self {
        Self {
            server: Some(server),
        }
    }

    pub fn try_latest_tv_snapshot(&mut self) -> Option<TvSnapshot> {
        self.server
            .as_mut()
            .and_then(ThreadedServer::try_latest_tv_snapshot)
    }

    pub fn try_recv_sfx(&mut self) -> Option<SfxCue> {
        self.server.as_mut().and_then(ThreadedServer::try_recv_sfx)
    }

    pub fn send_host_command(&self, cmd: HostCommand) -> Result<(), String> {
        match &self.server {
            Some(server) => server.send_host_command(cmd),
            None => Err("no live server attached".to_owned()),
        }
    }

    pub fn shutdown(&mut self) {
        if let Some(server) = self.server.take() {
            server.shutdown();
        }
    }

    pub fn primary_join_url(&self) -> Option<&str> {
        self.server.as_ref().map(|s| s.primary_join_url.as_str())
    }
}

/// Optional Bevy message emitted whenever the server sends an audio cue.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SfxCueMessage(pub SfxCue);

/// Latest synchronized TV state shared across the 3D scene and HUD overlay systems.
#[derive(Resource, Debug, Clone, Default)]
pub struct LatestTvState {
    pub snapshot: Option<TvSnapshot>,
    pub cabo_view: Option<CaboTvView>,
    pub revision: u64,
    pub changed: bool,
    pub last_error: Option<String>,
}

impl LatestTvState {
    /// Seeds state from an initial snapshot (e.g. immediately after spawning the server).
    pub fn from_snapshot(snapshot: TvSnapshot) -> Self {
        let mut state = Self::default();
        state.apply_snapshot(snapshot);
        state
    }

    /// Replaces the current TV snapshot and parses the game-specific CABO view if active.
    pub fn apply_snapshot(&mut self, snapshot: TvSnapshot) {
        let parsed = if snapshot.room.selected_game_id == game_cabo::GAME_ID {
            match &snapshot.active_game_view {
                Some(raw) => match serde_json::from_value::<CaboTvView>(raw.clone()) {
                    Ok(view) => {
                        self.last_error = None;
                        Some(view)
                    }
                    Err(err) => {
                        let msg = format!("failed to parse CaboTvView: {err}");
                        tracing::warn!("{msg}");
                        self.last_error = Some(msg);
                        None
                    }
                },
                None => {
                    self.last_error = None;
                    None
                }
            }
        } else {
            self.last_error = None;
            None
        };

        self.cabo_view = parsed;
        self.snapshot = Some(snapshot);
        self.revision = self.revision.saturating_add(1);
        self.changed = true;
    }

    /// Convenience helper for sending a [`HostCommand`] error notice into UI status.
    pub fn record_error(&mut self, message: impl Into<String>) {
        self.last_error = Some(message.into());
    }
}

/// Polls the in-process threaded server once per frame and forwards state + SFX cues into ECS.
pub fn poll_server_state(
    mut bridge: ResMut<ServerBridge>,
    mut tv_state: ResMut<LatestTvState>,
    mut sfx_writer: MessageWriter<SfxCueMessage>,
) {
    tv_state.changed = false;

    if let Some(snapshot) = bridge.try_latest_tv_snapshot() {
        tv_state.apply_snapshot(snapshot);
    }

    while let Some(cue) = bridge.try_recv_sfx() {
        sfx_writer.write(SfxCueMessage(cue));
    }
}
