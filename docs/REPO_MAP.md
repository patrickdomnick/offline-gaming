# Repository Map

Quick crate-by-crate and directory ownership map for **offline-gaming**.

## Workspace Crates (`crates/`)

| Crate | Package Name | Default Member | Purpose |
| ----- | ------------ | -------------- | ------- |
| `crates/platform-core` | `platform-core` | Yes | Zero-IO shared domain contracts: `GameModule` trait, `TableSceneSpec` (`SeatCardLayout`, `SceneCard`, `SceneSeat`, `SceneStanding`), `VisualPackSummary` / `VisualPackTheme` / `VisualPackStrings` / `CardKeySpec`, `GameEvent` / `PrivateRevealEvent`, `PlayerId` / `SessionToken` / `RoomCode`, `MAX_ROOM_SEATS = 8`, PlayLink `AVATAR_CATALOG`, `ClientMsg` / `ServerMsg` / `TvSnapshot` / `HostCommand`, 22 `SfxCue`s, and schema-driven `RuleFieldSchema` / `RulePreset` validation. |
| `crates/game-cabo` | `game-cabo` | Yes | CABO (Official 2nd Edition), `cabo`, 2–4p, 52 cards, 15 `card_key`s, strict memory peeks, Kamikaze, exact `100 → 50` reset, 4 presets, bot, and fuzz tests. |
| `crates/game-uno` | `game-uno` | Yes | UNO, `uno`, 2–8p, 108 cards, 55 `card_key`s, stacking `+2`/`+4`, draw-until-playable, 7–0 swaps, Jump-In, UNO catch penalty, 3 presets, bot, and fuzz tests. |
| `crates/game-flip7` | `game-flip7` | Yes | Flip 7, `flip7`, 2–8p, 94 cards, 23 `card_key`s, push-your-luck modifiers & Freeze / Flip Three / Second Chance actions, 4 presets, bot, and fuzz tests. |
| `crates/game-flip7-vengeance` | `game-flip7-vengeance` | Yes | Flip 7: With a Vengeance (*Voll Fies*), `flip7-vengeance`, 2–8p, 108 cards, 28 `card_key`s, Zero Lock, Unlucky 7, Lucky 13, negative modifiers, Brutal Mode, sabotage actions, 4 presets, bot, and fuzz tests. |
| `crates/game-nope` | `game-nope` | Yes | NOPE!, `nope`, 2–6p, 104 cards (92 basic), 37 `card_key`s, reverse-shedding knockout, Reset/Invisible/Nominate actions, 3 presets, bot, and fuzz tests. |
| `crates/game-skyjo` | `game-skyjo` | Yes | Skyjo, `skyjo`, 2–8p, 150 cards, 16 `card_key`s, 3×4 grid, column clears, double opener penalty, 4 presets, bot, and fuzz tests. |
| `crates/game-exploding-kittens` | `game-exploding-kittens` | Yes | Exploding Kittens, `exploding-kittens`, 2–8p, 56-card Base / Party Pack (6–8p auto-scaling), 14 `card_key`s, strict untimed turn-based Pass/Nope prompt, combos, secret Defuse insert, 3 presets, bot, and fuzz tests. |
| `crates/game-wizard` | `game-wizard` | Yes | Wizard, `wizard`, 3–6p, 60-card base / 67-card AMIGO Anniversary deck (Dragon, Fairy, Bomb, Werewolf, Juggler 7.5, Cloud 9.75, Shapeshifter), 62 `card_key`s, hidden bidding, Screw the Dealer, 4 presets, bot, and fuzz tests. |
| `crates/server` | `offline-gaming-server` | Yes | Reusable in-process & standalone Axum HTTP + WebSocket room server: `GameRegistry` (all 8 games), sandboxed `PackStore` (`packs.rs` — `.zip` import, SVG/CSS/hex validation, `/api/packs/*` & `/packs/*`), `PresetStore`, embeds `web-dist/` via `rust-embed`, offline SVG QR codes, mDNS (`play.local` + `_offlinegaming._tcp.local.`), spectator auto-demote/promote, bot loop, and `TvSnapshot` updates. |
| `crates/host-headless` | `host-headless` | Yes | Lightweight CLI host (`--data-dir`, `--packs-dir`, `--web-dir`) running `offline-gaming-server` without a GPU or window. Used for fast dev loops, Linux/Raspberry Pi party boxes, and headless Chromium E2E testing. |
| `crates/client-web` | `client-web` | No (WASM) | Single-threaded Leptos (`0.8.24`, CSR) WASM phone controller + `/tv` browser mirror (`default-features = false` on all 8 game crates so engine/bot edits don't invalidate WASM). Renders all 8 games, Host-only Visual Pack manager, reactive pack theming/strings/SFX (`22` Web Audio cues), zero external CDNs/URLs, no `SharedArrayBuffer`, no `navigator.gpu`, and no `serviceWorker`. Includes `Trunk.toml` + `index.trunk.html` for live dev reload on `:8081`. |
| `crates/host-tv` | `host-tv` | No (Bevy) | Desktop 3D living-room TV host built with Bevy (`0.20.1`). Hosts `offline-gaming-server` in-process (`--packs-dir`, `--watch-packs`, `F5` reload), renders every game via the data-driven `TableSceneSpec` 3D renderer (Low/Medium/High PBR + optional experimental `solari` raytracing + Visual Pack textures/tints), and supports optional `dev` (`bevy/dynamic_linking`), `desktop-audio`, and `gamepad` features. Also supports `--screenshot-out` and `--exit-after-frames` for automated GPU E2E checks. |
| `crates/xtask` | `xtask` | No (Tooling) | Pure-Rust cross-platform task runner (`cargo xtask setup | build-web [--dev] | dev [--tv] [--watch-packs] | verify-fast | verify-full [--gpu] [--tv-gpu] | e2e [--gpu] [--tv]`) replacing bash-only scripts on Windows, macOS, and Linux. |

> **Why `default-members` skips `client-web` and `host-tv`:** Running `cargo test` and `cargo clippy` stays fast during daily development across `platform-core`, all 8 game crates, `server`, and `host-headless` without compiling Bevy or `wasm32-unknown-unknown`.

## Key Top-Level Paths

| Path | Ownership / Purpose |
| ---- | ------------------- |
| `.github/workflows/` | SHA-pinned CI (`ci.yml`), CodeQL (`codeql.yml`), supply-chain (`security.yml`), Dependabot auto-merge, Release Please, and cross-platform `release-binaries.yml`. |
| `.github/ISSUE_TEMPLATE/` | Structured bug/feature forms and `config.yml`. |
| `crates/xtask/` | Cross-platform Rust task runner (`cargo xtask ...`, aliased in `.cargo/config.toml`). |
| `bacon.toml` | Background checker / auto-restart config (`check`, `clippy`, `test`, `run-headless`, `run-tv`). |
| `scripts/setup-tools.sh` | Shell wrapper installing `wasm32-unknown-unknown`, prebuilt `wasm-bindgen-cli` (`0.2.132`), `cargo-deny` (`0.22.3` on Linux), and `playwright-core`. |
| `scripts/build-web.sh` | Builds `crates/client-web` (`--dev` uses `wasm-dev`; default uses `wasm-release`) and outputs to `crates/server/web-dist/`. |
| `scripts/check-contracts.mjs` | <100 ms guard (6 checks): offline URLs, forbidden browser APIs, workflow SHA pinning, Release Please version sync, wiki sidebar links, and `game-catalog-and-mod-docs`. |
| `scripts/check-conventional-commit.mjs` | PR title validator for Conventional Commits. |
| `scripts/classify-dependabot-pr.mjs` | Classifies Dependabot PRs to auto-merge minor/patch/security and hold major or pinned `wasm-bindgen` bumps. |
| `scripts/publish-wiki.sh` | Syncs `docs/wiki/*.md` to the GitHub Wiki repository. |
| `docs/adr/` | Architecture Decision Records explaining major technical choices. |
| `docs/specs/` | Living platform, game-rule, and verification specifications. |
| `docs/wiki/` | Source of truth for the GitHub Wiki (mirrored via `scripts/publish-wiki.sh`). |
| `tests/e2e/` | Playwright Chromium E2E playtests (`run-e2e.mjs` with optional `E2E_GPU=1` + `run-tv-gpu-e2e.mjs` for native Bevy 3D `host-tv` GPU verification). |
| `deny.toml` | `cargo-deny` v2 configuration (advisories, permissive license allow-list, bans, sources). |
| `Makefile` | Single-entry targets (`setup`, `verify-fast`, `verify-full`, `dev`, `run-tv`, `run-tv-solari`, `e2e`, `audit`, `contracts`, `clean`). |
