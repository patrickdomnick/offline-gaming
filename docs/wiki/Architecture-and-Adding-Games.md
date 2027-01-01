# Architecture & Adding Games

**offline-gaming** separates shared game contracts, individual game engines, LAN transport, browser UI, and 3D TV rendering into clean Cargo crates.

## High-Level Architecture

```mermaid
flowchart TD
    Core["platform-core (GameModule, Protocol, Rule Schema, Avatars)"]
    Cabo["game-cabo (Rules, Scoring, Bots, Fuzz)"]
    Uno["Future: game-uno / game-skyjo / game-flip7"]
    Server["offline-gaming-server (Axum HTTP/WS, QR, mDNS, Presets)"]
    Headless["host-headless (CLI / Raspberry Pi / CI E2E)"]
    TV["host-tv (Bevy 3D Stage, Audio, Gamepad, Solari)"]
    Mobile["Future: Native Android / iOS Host Wrappers"]
    Web["client-web (Leptos Single-Threaded WASM Phone UI)"]

    Core --> Cabo
    Core --> Uno
    Core --> Server
    Cabo --> Server
    Uno -.-> Server
    Web -- "rust-embed (web-dist/)" --> Server
    Server --> Headless
    Server -- "in-process TvSnapshot / HostCommand" --> TV
    Server -. "in-process" .-> Mobile
    Web <-- "LAN HTTP + WebSocket /ws" --> Server
```

### Why This Design Scales

1. **One authoritative server (`crates/server`)**: Embedded in `host-tv`, standalone in `host-headless`, and ready to embed in future native Android/iOS host apps via Rust FFI.
2. **Zero-leak projections**: Every `GameModule` computes `project_for_player(state, viewer)` and `project_for_tv(state)` separately.
3. **Zero external assets**: `client-web` compiles to a single-threaded WASM bundle embedded right inside the binary via `rust-embed`.
4. **Fast default workspace**: `Cargo.toml` `default-members` excludes `client-web` and `host-tv`, keeping routine `cargo test` fast.

## Step-by-Step: Adding a New Game (`game-uno`, `game-skyjo`, `game-flip7`)

1. **Create the crate**:
   Add `crates/game-<id>/Cargo.toml` depending on `platform-core.workspace = true`, `serde`, `serde_json`, `rand`, `rand_chacha`, and add it to root `Cargo.toml` `members` and `default-members`.

2. **Implement `GameModule`** (`crates/platform-core/src/game.rs`):
   - `descriptor(&self) -> GameDescriptor` — Define `id`, `name`, `tagline`, player bounds, declarative `rule_schema`, `default_rules`, and `built_in_presets`.
   - `validate_rules(&self, rules)` — Call `validate_rules_against_schema` plus any cross-field checks.
   - `new_match(&self, players, rules, seed)` — Create deterministic match state using `rand_chacha::ChaCha8Rng::seed_from_u64(seed)`.
   - `apply_action(&self, state, player_id, action)` — Validate turn/phase, mutate state atomically, return `Vec<GameEvent>` (`GameEvent::with_reveal` for strictly private peeks).
   - `start_next_round(&self, state, seed)` — Transition cleanly to the next round when `!is_match_over(state)`.
   - `project_for_player(&self, state, viewer)` — Strip **every** hidden card or deck order the `viewer` (`None` = spectator) is not allowed to see.
   - `project_for_tv(&self, state)` — Return public table visuals only (never face-down values).
   - `is_match_over(&self, state)` — Return `true` when final standings are locked.
   - `bot_decide(&self, state, bot_id, rng_seed)` — Pick a legal move using only information legitimately known to `bot_id`.

3. **Register in `crates/server`**:
   Add the game module to the server's game catalog registry so lobbies can select it dynamically via `SelectGame { game_id }`.

4. **Add Phone UI (`crates/client-web`)**:
   Render the game's `PlayerView` controller screen and send `ClientMsg::GameAction { action }`. Lobby rule editors automatically adapt from `GameDescriptor.rule_schema` with zero extra lobby code!

5. **Optional 3D Staging (`crates/host-tv`)**:
   Map the game's `TvView` to custom Bevy 3D props, animations, and camera cues.

6. **Verify thoroughly**:
   - Deterministic unit tests covering edge rules and scoring.
   - Seeded fuzz test playing 500+ full matches asserting invariants and zero hidden-state leakage.
   - Playwright E2E scenario in `tests/e2e/` driving real phone contexts.

## Future Native Mobile Hosts

Because `offline-gaming-server` is a pure Rust library exposing `TvSnapshot` and `HostCommand`, future Android/iOS host apps can run the exact same LAN party server right on a phone or tablet — using the `_offlinegaming._tcp.local.` mDNS beacon already advertised by `crates/server` for automatic discovery.
