# Architecture & Adding Games

**offline-gaming** separates shared game contracts, individual game engines, LAN transport, zero-code Visual Packs, browser UI, and data-driven 3D TV rendering into clean Cargo crates.

## High-Level Architecture

```mermaid
flowchart TD
    Core["platform-core (GameModule, TableSceneSpec, VisualPack, Rule Schema, 22 SfxCue)"]
    Games["8 Game Crates (cabo, uno, flip7, flip7-vengeance, nope, skyjo, exploding-kittens, wizard)"]
    Packs["Zero-Code Visual Packs (--packs-dir / ZIP Import / Sanitizer)"]
    Server["offline-gaming-server (Axum HTTP/WS, GameRegistry, PackStore, PresetStore, QR, mDNS)"]
    Headless["host-headless (CLI / Raspberry Pi / CI E2E)"]
    TV["host-tv (Bevy 3D TableSceneSpec Renderer, Audio, Gamepad, Solari)"]
    Mobile["Future: Native Android / iOS Host Wrappers"]
    Web["client-web (Leptos Single-Threaded WASM Phone + /tv Mirror)"]

    Core --> Games
    Core --> Server
    Games --> Server
    Packs --> Server
    Web -- "rust-embed (web-dist/)" --> Server
    Server --> Headless
    Server -- "in-process TvSnapshot / TableSceneSpec / HostCommand" --> TV
    Server -. "in-process" .-> Mobile
    Web <-- "LAN HTTP + /packs/* + WebSocket /ws" --> Server
```

### Why This Design Scales

1. **One authoritative server (`crates/server`)**: Embedded in `host-tv`, standalone in `host-headless`, and ready to embed in future native Android/iOS host apps via Rust FFI.
2. **Data-driven 3D TV stage (`TableSceneSpec`)**: Every `GameModule` projects a universal `TableSceneSpec` (`SeatCardLayout::{Row, Grid, Fan, Stack}`, `SceneCard`, `SceneSeat`, `SceneStanding`, deck/discard counts, alert banners, and podium flags). Bevy `host-tv` renders all 8 games — plus custom Visual Pack card textures and felt/spotlight tints — with zero game-specific 3D code per title.
3. **Zero-leak projections**: Every `GameModule` computes `project_for_player(state, viewer)` and `project_for_tv(state)` separately, ensuring face-down values, opponent hands, deck order, and Defuse insertion positions never leave the server.
4. **Zero-code modding (`PackStore`)**: Sandboxed `.zip` uploads and disk-backed `packs/<id>/` directories serve custom card art, audio cues, backdrops, fonts, CSS, theme palettes, localized strings, and validated read-only presets without recompiling Rust. See [Visual Packs & Modding](Visual-Packs-and-Modding.md).
5. **Zero external assets**: `client-web` compiles to a single-threaded WASM bundle embedded right inside the binary via `rust-embed` (and depends on `game-*` crates with `default-features = false` so engine/bot edits don't invalidate WASM builds).
6. **Fast default workspace**: `Cargo.toml` `default-members` excludes `client-web`, `host-tv`, and `xtask`, keeping routine `cargo xtask verify-fast` fast across `platform-core`, all 8 game crates, `server`, and `host-headless`.

## Step-by-Step: Adding a New Game

1. **Create the crate**:
   Add `crates/game-<id>/Cargo.toml` depending on `platform-core.workspace = true`, `serde`, `serde_json`, `rand`, `rand_chacha`, and add it to root `Cargo.toml` `members`, `default-members`, and `[workspace.dependencies]`.

2. **Implement `GameModule`** (`crates/platform-core/src/game.rs`):
   - `descriptor(&self) -> GameDescriptor` — Define `id`, `name`, `tagline`, player bounds (capped at `MAX_ROOM_SEATS = 8`), declarative `rule_schema`, `default_rules`, `built_in_presets`, and canonical `card_keys` (`Vec<CardKeySpec>`) for Visual Packs.
   - `validate_rules(&self, rules)` — Call `validate_rules_against_schema` plus any cross-field checks.
   - `new_match(&self, players, rules, seed)` — Create deterministic match state using `rand_chacha::ChaCha8Rng::seed_from_u64(seed)`.
   - `apply_action(&self, state, player_id, action)` — Validate turn/phase, mutate state atomically, return `Vec<GameEvent>` (`GameEvent::with_reveal` for strictly private peeks).
   - `start_next_round(&self, state, seed)` — Transition cleanly to the next round when `!is_match_over(state)`.
   - `project_for_player(&self, state, viewer)` — Strip **every** hidden card or deck order the `viewer` (`None` = spectator) is not allowed to see.
   - `project_for_tv(&self, state)` — Return public table visuals only (never face-down values).
   - `project_table_scene(&self, state) -> TableSceneSpec` — Map the game's table state into the universal Bevy 3D scene representation (using the exact `card_key`s from `descriptor().card_keys`).
   - `is_match_over(&self, state)` — Return `true` when final standings are locked.
   - `bot_decide(&self, state, bot_id, rng_seed)` — Pick a legal move using only information legitimately known to `bot_id`.

3. **Register in `crates/server/src/registry.rs`**:
   Add `registry.register(game_<id>::<Struct>)` inside `GameRegistry::default_catalog()` so lobbies can select it dynamically via `SelectGame { game_id }`.

4. **Add Phone & `/tv` Mirror UI (`crates/client-web/src/games/`)**:
   Render the game's `PlayerView` controller screen, wire `card_asset_url` / `localized_label` for Visual Pack support, and send `ClientMsg::GameAction { action }`. Lobby rule editors and Visual Pack pickers adapt automatically from `GameDescriptor`.

5. **3D Staging Comes Free (`crates/host-tv`)**:
   Because `host-tv` reads `TableSceneSpec` directly, new games immediately appear on the 3D PlayLink stage (with optional Visual Pack artwork and studio palette overrides).

6. **Verify & Document**:
   - Deterministic unit tests covering edge rules and scoring.
   - Seeded fuzz test playing hundreds of full matches asserting invariants and zero hidden-state leakage.
   - Update `docs/wiki/Game-Catalog-and-Rules.md`, add a dedicated `docs/wiki/Game-<Name>.md` page (and link it in `docs/wiki/_Sidebar.md`), update `docs/wiki/Visual-Packs-and-Modding.md` (`card_key` table), and add the game to `game-catalog-and-mod-docs` in `scripts/check-contracts.mjs`.
   - Playwright E2E scenario in `tests/e2e/` driving real phone contexts.

## Future Native Mobile Hosts

Because `offline-gaming-server` is a pure Rust library exposing `TvSnapshot` and `HostCommand`, future Android/iOS host apps can run the exact same LAN party server right on a phone or tablet — using the `_offlinegaming._tcp.local.` mDNS beacon already advertised by `crates/server` for automatic discovery.
