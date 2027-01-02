use bevy::prelude::{Message, MessageWriter, ResMut, Resource};
use offline_gaming_server::ThreadedServer;
use platform_core::{
    HostCommand, MAX_ROOM_SEATS, PlayerId, PlayerPresence, SfxCue, TableSceneSpec, TvSnapshot,
    VisualPackSummary,
};
use std::collections::BTreeMap;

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

    pub fn try_latest_presence(&mut self) -> Option<BTreeMap<PlayerId, PlayerPresence>> {
        self.server
            .as_mut()
            .and_then(ThreadedServer::try_latest_presence)
    }

    pub fn try_recv_sfx(&mut self) -> Option<SfxCue> {
        self.server.as_mut().and_then(ThreadedServer::try_recv_sfx)
    }

    /// Reads an asset file (e.g. `"cards/rank_0.png"`) from an installed Visual Pack.
    /// Returns `None` when running without a live server (such as headless tests).
    pub fn read_pack_asset(&self, pack_id: &str, rel_path: &str) -> Option<Vec<u8>> {
        self.server
            .as_ref()
            .and_then(|server| server.read_pack_asset(pack_id, rel_path))
    }

    /// Reads a player's uploaded selfie photo from in-memory room storage.
    pub fn read_avatar_photo(
        &self,
        player_id: &platform_core::PlayerId,
    ) -> Option<(Vec<u8>, &'static str)> {
        self.server
            .as_ref()
            .and_then(|server| server.read_avatar_photo(player_id))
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

/// Latest synchronized game-agnostic TV state shared across the 3D scene and HUD overlay systems.
#[derive(Resource, Debug, Clone, Default)]
pub struct LatestTvState {
    pub snapshot: Option<TvSnapshot>,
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

    /// Replaces the current TV snapshot and bumps the change revision counter.
    pub fn apply_snapshot(&mut self, snapshot: TvSnapshot) {
        self.last_error = None;
        self.snapshot = Some(snapshot);
        self.revision = self.revision.saturating_add(1);
        self.changed = true;
    }

    /// Returns the universal data-driven [`TableSceneSpec`] for the active game, if any.
    pub fn table_scene(&self) -> Option<&TableSceneSpec> {
        self.snapshot.as_ref()?.table_scene.as_ref()
    }

    /// Returns the active [`VisualPackSummary`] for the currently selected game.
    /// Falls back to matching `room.active_packs[selected_game_id]` inside `visual_packs`.
    pub fn active_pack(&self) -> Option<&VisualPackSummary> {
        let snapshot = self.snapshot.as_ref()?;
        if let Some(pack) = snapshot.active_pack.as_ref() {
            return Some(pack);
        }
        let gid = snapshot.room.selected_game_id.as_deref()?;
        let pack_id = snapshot.room.active_packs.get(gid)?;
        snapshot.visual_packs.iter().find(|p| &p.id == pack_id)
    }

    /// Returns all discovered Visual Packs advertised in the latest snapshot.
    pub fn visual_packs(&self) -> &[VisualPackSummary] {
        self.snapshot
            .as_ref()
            .map(|s| s.visual_packs.as_slice())
            .unwrap_or(&[])
    }

    /// Returns the maximum seat count allowed in the room.
    pub fn max_seats(&self) -> usize {
        self.snapshot
            .as_ref()
            .map(|s| s.room.max_seats)
            .unwrap_or(MAX_ROOM_SEATS)
    }

    /// Returns the currently selected game ID.
    pub fn selected_game_id(&self) -> Option<&str> {
        self.snapshot.as_ref()?.room.selected_game_id.as_deref()
    }

    /// Resolves the effective display title, honoring active Visual Pack `strings.game_title`.
    pub fn effective_game_title(&self) -> String {
        let Some(snapshot) = self.snapshot.as_ref() else {
            return "Offline Gaming Arena".to_owned();
        };
        resolve_game_title(snapshot, self.active_pack())
    }

    /// Convenience helper for sending a [`HostCommand`] error notice into UI status.
    pub fn record_error(&mut self, message: impl Into<String>) {
        self.last_error = Some(message.into());
    }
}

/// Resolves the active game's display title from pack overrides, scene spec, catalog, or game ID.
pub fn resolve_game_title(
    snapshot: &TvSnapshot,
    active_pack: Option<&VisualPackSummary>,
) -> String {
    if let Some(title) = active_pack
        .and_then(|p| p.strings.as_ref())
        .and_then(|s| s.game_title.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return title.to_owned();
    }
    if let Some(title) = snapshot
        .table_scene
        .as_ref()
        .map(|s| s.game_title.trim())
        .filter(|s| !s.is_empty())
    {
        return title.to_owned();
    }
    if let Some(gid) = snapshot.room.selected_game_id.as_deref() {
        if let Some(desc) = snapshot.game_catalog.iter().find(|g| g.id == gid) {
            return desc.name.clone();
        }
        if !gid.trim().is_empty() {
            return gid.to_uppercase();
        }
    }
    "Offline Gaming Arena".to_owned()
}

/// Latest ephemeral diegetic presence cues streamed from smartphones and AI bots.
#[derive(Resource, Debug, Clone, Default)]
pub struct LatestPresenceState {
    pub states: BTreeMap<PlayerId, PlayerPresence>,
    pub revision: u64,
    pub changed: bool,
}

impl LatestPresenceState {
    pub fn apply(&mut self, states: BTreeMap<PlayerId, PlayerPresence>) {
        self.states = states;
        self.revision = self.revision.saturating_add(1);
        self.changed = true;
    }

    pub fn get(&self, player_id: &PlayerId) -> Option<&PlayerPresence> {
        self.states.get(player_id)
    }
}

/// Polls the in-process threaded server once per frame and forwards state, presence, and SFX cues into ECS.
pub fn poll_server_state(
    mut bridge: ResMut<ServerBridge>,
    mut tv_state: ResMut<LatestTvState>,
    mut presence_state: Option<ResMut<LatestPresenceState>>,
    mut sfx_writer: MessageWriter<SfxCueMessage>,
) {
    tv_state.changed = false;
    if let Some(p) = presence_state.as_deref_mut() {
        p.changed = false;
    }

    if let Some(snapshot) = bridge.try_latest_tv_snapshot() {
        tv_state.apply_snapshot(snapshot);
    }
    if let Some(states) = bridge.try_latest_presence()
        && let Some(p) = presence_state.as_deref_mut()
    {
        p.apply(states);
    }

    while let Some(cue) = bridge.try_recv_sfx() {
        sfx_writer.write(SfxCueMessage(cue));
    }
}
