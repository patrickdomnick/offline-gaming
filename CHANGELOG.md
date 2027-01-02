# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Releases and changelog entries are automated with [Release Please](https://github.com/googleapis/release-please-action).

## [0.6.0](https://github.com/patrickdomnick/offline-gaming/compare/v0.5.0...v0.6.0) (2027-01-02)


### Features

* **platform-core,server,client-web:** add backward-compatible `TableScene` stage modes (`StageMode`, `tension_level`, `focus_player_id`, `secondary_player_id`, `prompt_title`, `prompt_detail`, `trump_card`, `show_direction_ring`, `SceneCard::secondary_accent_hex`) and purely diegetic real-time player presence (`PresenceActivity`, `ClientMsg::Presence`, `ServerMsg::PresenceUpdate`, plus synthetic AI thinking beats)
* **host-tv:** add `director.rs` (visible-arc 1–4p seating, Smart Hero Framing camera, `ActiveHeroGrid`, `EscalationLane`, upright held `Fan` hands with ornate backs, upright `TrumpStand`), `vfx.rs` (floating spotlight dust motes and SFX-driven 3D particle bursts), `Hdr` + `Bloom` + `TonyMcMapface` + 4× MSAA rendering, avatar gaze tracking (`AvatarHeadMarker`) with flush `NotShadowCaster` faceplates, tension-driven chiaroscuro lighting, secondary target spotlight + reticle, Living 3D Lobby compact right rail, and procedural filtered-noise cardstock/explosion/ambience Foley (`audio.rs`)
* **games,client-web:** emit `StageMode` and `tension_level` across all 8 game crates (`cabo`, `skyjo`, `uno`, `nope`, `flip7`, `flip7-vengeance`, `exploding-kittens`, `wizard`), add full-bleed color tiles & dual-color splits, Skyjo passive opponent glance drawer, Wizard dedicated upright trump stand, and refreshed E2E screenshots
* **xtask,devx:** add hardware-aware `cargo xtask build-local`, GPU `doctor`, `test-kit`, `scripts/kit.ps1`, and `tests/e2e/playtest-sandbox.mjs`

### Bug Fixes

* **game-skyjo:** stop leaking secret `DrawDeck` card face values in TV `TableScene` and fix `val_`→`card_key` mismatch
* **game-flip7,game-flip7-vengeance:** restore distinct `FROZEN` badge, highlight target players on Freeze/Flip 3, and surface `forced_draw_remaining`
* **game-exploding-kittens:** filter eliminated seats from target selectors, fix `is_my_turn` sub-phase phone controls, and fix singular/plural copy
* **game-nope:** fix illegal `Draw (+N)` enablement when a player can play, show hand counts and dual-color labels, and disable direction ring
* **game-wizard,game-uno:** fix Wizard Juggler/Cloud suit-picker trigger and UNO `WILD` badge clipping / `call_uno` consistency
* **host-tv,e2e:** remove noisy `ContactShadows` causing checkerboard acne on GTX 1650, sanitize unsupported Unicode glyphs in Bevy UI, and add `rustlib` to Windows `PATH` in `tests/e2e/run-tv-gpu-e2e.mjs`

## [0.5.0](https://github.com/patrickdomnick/offline-gaming/compare/v0.4.1...v0.5.0) (2027-01-02)


### Features

* **host-tv:** add true-to-phone 3D avatars (`avatars.rs`) matching head shape, colors, eyes, selfie photo (with JPEG/WebP decoding), hair, hats, glasses, and animated reaching hands, paired with a Catan/PlayLink-style horizontal portrait strip HUD
* **host-tv:** add Buckshot-Roulette-inspired chiaroscuro studio lighting, hanging pendant lamp, 96-segment woven baize felt table with brass trim and dark-walnut rail/trays, orbiting turn chevrons, sliding dealer puck, high-res `256×384` procedural cards (`textures.rs`), and tighter dynamic tabletop camera framing
* **games,host-tv:** emit `SceneAnimationHint`s across all 8 game crates (`cabo`, `uno`, `skyjo`, `flip7`, `flip7-vengeance`, `nope`, `exploding-kittens`, `wizard`) driven by live 3D card choreography (`choreography.rs`: parabolic flight arcs, crossing swaps, inspection peek/spy lifts, deal bursts, upright held cards, pulse rings, spotlight pulse, and trauma micro-shake)

### Bug Fixes

* **host-tv:** fix Draw Deck white slab occlusion via dedicated `DeckStackBodyMarker` underneath the face-down patterned card back
* **host-tv:** fix tabletop layer heights so woven felt, brass collar, trays, and player cards sit cleanly above the walnut wood rail
* **host-tv:** exclude the hanging pendant lamp from shadow casting and Solari RT BLAS to eliminate its dark oval shadow on the table
* **host-tv:** replace non-ASCII `·` bullets in `ui.rs` with `|` to avoid missing-glyph boxes in Bevy's built-in font

## [0.4.1](https://github.com/patrickdomnick/offline-gaming/compare/v0.4.0...v0.4.1) (2027-01-02)


### Features

* **room,protocol:** add IP-based LAN device seat recall on new tabs (`ConnectInfo<SocketAddr>`, `Participant.known_ips`), `ClientMsg::Resume` / `ServerMsg::ResumeDenied`
* **room:** mirror live state and `PrivateReveal` across all active tabs bound to the same seat
* **room:** add unique nickname disambiguation (`ensure_unique_name`) for distinct devices joining with the same name

### Bug Fixes

* **http:** replace 24-hour `max-age=86400` caching on unhashed web assets with `no-cache` plus `?v=<version>-<room_code>` query stamping in `index.html` and SPA fallbacks
* **client-web:** fix stuck `"Reconnecting to your seat…"` state on stale tokens, kicks, takeovers, and errors
* **client-web:** avoid premature `Connected` status in `ws.rs` and log/toast `ServerMsg` decode failures instead of silently dropping them

## [0.4.0](https://github.com/patrickdomnick/offline-gaming/compare/v0.3.1...v0.4.0) (2027-01-02)


### Features

* **studio:** add Studio Main Menu with no preselected game, per-game visual design languages, collapsed Visual Packs drawer, and current-game-only house rules
* **avatar:** expand PlayLink character customizer (head shapes, colors, caps, eyes, glasses, hair) and add selfie photo upload API (`/api/avatar-photo`)
* **host-tv:** add global `HostSettings`, multi-channel audio controls (SFX, ambience, narrator, mute), and live gamepad detection/HUD with button prompts and unmapped HID fallback
* **room,ui:** add host player management to remove humans/bots (`KickPlayer`/`RemoveBot`) and combine/merge lobby seats (`CombinePlayers` with multi-socket WebSocket rebinding) on both native TV host and host phone, plus clickable 8-game TV lobby picker
* **tv:** add Catan-style HUD, UNO-style turn ring, card animations, and zoomed card-focused Bevy 3D camera

### Bug Fixes

* **host-tv:** fix Vulkan Solari path-tracing `STORAGE_BINDING` / `Msaa::Off` camera configuration and `Torus::new(inner, outer)` ring geometry
* **e2e:** eliminate flaky TOCTOU image-load race in `tests/e2e/all-games-and-mods-e2e.spec.mjs` (`testVisualPackLifecycle`)

### Dependencies

* upgrade `rand` (`0.8` -> `0.10`) and `rand_chacha` (`0.3` -> `0.10`) across all 8 game crates and server
* remove unused `getrandom` dependency from `client-web`
* update lockfile (`anyhow` `1.0.107`, `thiserror` `2.0.32`)

## [0.3.1](https://github.com/patrickdomnick/offline-gaming/compare/v0.3.0...v0.3.1) (2027-01-02)


### Bug Fixes

* **devx:** migrate deprecated `address` field to `addresses` in `crates/client-web/Trunk.toml` (trunk `0.22.3`)

### Documentation

* update `CONTRIBUTING.md` with cross-platform `cargo xtask` workflow, hot-reload/GPU tips, and optional local dev tools (`trunk`, `bacon`, `cargo-nextest`)

## [0.3.0](https://github.com/patrickdomnick/offline-gaming/compare/v0.2.0...v0.3.0) (2027-01-02)


### Features

* **devx:** add cross-platform pure-Rust `crates/xtask` runner (`setup`, `build-web`, `verify-fast`, `verify-full`, `e2e`, `dev`) and `.cargo/config.toml` `xtask` alias
* **devx:** add `crates/client-web/Trunk.toml` + `index.trunk.html` (with `/api`, `/packs`, `/ws` proxies) and root `bacon.toml` for live dev reload and backend auto-restart
* **packs:** add monotonic `VisualPackSummary.revision`, `--watch-packs` live disk watcher on `host-headless` and `host-tv`, `F5` reload shortcut in `host-tv`, and automatic cache busting (`?v=<rev>` + `CardMaterialCache` invalidation)
* **e2e:** add Windows `.exe`/Chrome/Edge detection, `E2E_GPU=1` hardware GPU mode, and `E2E_SCREENSHOT_DIR` to `tests/e2e/run-e2e.mjs`
* **e2e:** add `tests/e2e/run-tv-gpu-e2e.mjs` plus `READY` handshake, `ShutdownSignal`, `--screenshot-out`, and `--exit-after-frames` hooks in `host-tv`
* **build:** add cross-platform Windows/macOS support to `scripts/setup-tools.sh` and `--dev` support to `scripts/build-web.sh`

### Bug Fixes

* **host-tv:** fix frame-1 Bevy ECS `error[B0001]` panic on every windowed launch by splitting `sync_tv_ui` into 6 disjoint systems and fixing `animate_studio_entities` query filters; add regression unit test validating all `run_windowed` `Update` systems
* **host-tv:** defer Solari RT fallback warning until after `GpuProbePlugin::finish` and prevent `F2` from cycling into `SolariPathTracing` when `SolariPlugins` was not installed at startup
* **server:** return `no-store` for unhashed non-HTML assets in debug and `--web-dir` mode while preserving `no-cache` for HTML and production cache headers for embedded release builds
* **ci:** fix Windows `import.meta.url` path comparison bug in `scripts/classify-dependabot-pr.mjs --self-test`
* **release:** sync `Cargo.lock` workspace crate versions with `Cargo.toml`

### Performance

* **build:** optimize dev profile debuginfo (`debug = "line-tables-only"`, `debug = 0` for dependencies), add fast `[profile.wasm-dev]` profile, and trim `tokio` workspace features
* **host-tv:** add opt-in `dev = ["bevy/dynamic_linking"]` feature for fast incremental 3D TV builds
* **client-web:** feature-gate `bot`/`engine`/`rand`/`rand_chacha` behind `default = ["engine"]` across all 8 game crates so `client-web` compiles pure view/action/rule types (`default-features = false`)

## [0.2.0](https://github.com/patrickdomnick/offline-gaming/compare/v0.1.0...v0.2.0) (2027-01-02)


### Features

* add visual packs, table scene spec, and 8-seat room support ([a00b16e](https://github.com/patrickdomnick/offline-gaming/commit/a00b16e7bcd3e1c5c5390e4a60cc566da954e72d))
* **games:** implement uno, flip7, flip7-vengeance, nope, skyjo, exploding-kittens, and wizard ([05dceb0](https://github.com/patrickdomnick/offline-gaming/commit/05dceb0304adeb3bc65bba606335dbe014c4c40c))
* implement game-cabo 2nd edition engine and docs/ci ([9ae8f99](https://github.com/patrickdomnick/offline-gaming/commit/9ae8f993042d43c38cb4ca0beb11590b67ed2b07))
* implement server, leptos wasm client, and bevy 3d tv host ([09243d6](https://github.com/patrickdomnick/offline-gaming/commit/09243d6b9482379e7d248e714e5361322287d490))
* **ui,tv:** add modded 8-game leptos client and data-driven bevy 3d table ([6ab5ea6](https://github.com/patrickdomnick/offline-gaming/commit/6ab5ea6b60cdabb868b47a3aded612b3ee1bde2a))


### Bug Fixes

* **ci:** fix release-please workspace versioning and cargo-audit permissions ([e8d5f71](https://github.com/patrickdomnick/offline-gaming/commit/e8d5f713b4d8d21d40ad74cb646b08ec51df4627))

## [0.1.0] - 2027-01-01

### Added

- Initial Rust workspace scaffolding (`platform-core`, `game-cabo`, `offline-gaming-server`, `host-headless`, `client-web`, `host-tv`).
- Shared `GameModule` trait, schema-driven rule engine (`RuleFieldSchema`, `RulePreset`, `validate_rules_against_schema`), PlayLink avatar catalog, and WebSocket/TV snapshot protocol.
- GitHub Actions CI, CodeQL, Dependabot auto-merge, `cargo-deny` / `cargo-audit` security checks, Release Please automation, and cross-platform release binary workflows.
- Architecture Decision Records (ADRs), living specifications, repository map, and GitHub Wiki documentation under `docs/`.
