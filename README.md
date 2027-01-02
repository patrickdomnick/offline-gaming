# Offline Arena — Local Wi-Fi Party Gaming Platform

[![CI](https://github.com/patrickdomnick/offline-gaming/actions/workflows/ci.yml/badge.svg)](https://github.com/patrickdomnick/offline-gaming/actions/workflows/ci.yml)
[![CodeQL](https://github.com/patrickdomnick/offline-gaming/actions/workflows/codeql.yml/badge.svg)](https://github.com/patrickdomnick/offline-gaming/actions/workflows/codeql.yml)
[![Security Audit](https://github.com/patrickdomnick/offline-gaming/actions/workflows/security.yml/badge.svg)](https://github.com/patrickdomnick/offline-gaming/actions/workflows/security.yml)
[![Release](https://img.shields.io/github/v/release/patrickdomnick/offline-gaming?include_prereleases&label=release)](https://github.com/patrickdomnick/offline-gaming/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/patrickdomnick/offline-gaming/total)](https://github.com/patrickdomnick/offline-gaming/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-100%25%20%28Bevy%20%2B%20Leptos%20WASM%29-orange.svg)](Cargo.toml)
[![Wiki](https://img.shields.io/badge/docs-Wiki-8b5cf6.svg)](https://github.com/patrickdomnick/offline-gaming/wiki)

**PlayStation PlayLink-style multiplayer party & card games over local Wi-Fi — zero internet, zero live servers, zero app installs for players.**

One host machine (a laptop/PC connected to a TV, or a future Android/iOS host app) runs a single self-contained Rust binary that serves both the **data-driven Bevy 3D TV stage (`TableSceneSpec`)** and a tiny **Leptos WebAssembly** mobile web client straight over LAN HTTP + WebSockets. Friends join your Wi-Fi, scan **one QR code**, and play immediately on their phones — with full table visibility so games remain playable even without seeing the TV.

Ships with **8 playable card games** (up to **8 seated players** with automatic Spectator balancing) and **zero-code Visual Packs** for custom cards, backdrops, palettes, fonts, SFX, strings, and bundled presets.

---

## Game Catalog (8 Built-In Titles)

| Game | `GAME_ID` | Players | Highlights |
| :--- | :--- | :---: | :--- |
| **CABO (2nd Edition)** | `cabo` | 2–4 | 52-card strict-memory bluffing, Peek/Spy/Swap, Kamikaze, exact `100 → 50` reset |
| **UNO** | `uno` | 2–8 | 108-card deck, stack `+2`/`+4`, draw-until-playable, 7–0 hand swap, Jump-In, UNO catch penalty |
| **Flip 7** | `flip7` | 2–8 | 94-card push-your-luck, `+N`/`×2` modifiers, Freeze, Flip Three, Second Chance |
| **Flip 7: With a Vengeance** | `flip7-vengeance` | 2–8 | 108-card *Voll Fies* edition, Zero Lock, Unlucky 7, Lucky 13, negative scoring, Brutal Mode, sabotage actions |
| **NOPE!** | `nope` | 2–6 | 104-card (92 basic) reverse-shedding knockout, Reset/Invisible/Nominate actions |
| **Skyjo** | `skyjo` | 2–8 | 150-card 3×4 grid, column clears, double opener penalty |
| **Exploding Kittens** | `exploding-kittens` | 2–8 | Auto-scaling Base (56) / Party Pack (6–8p), strict untimed turn-based Pass/Nope prompt, combos, secret Defuse insert |
| **Wizard** | `wizard` | 3–6 | 60-card base / 67-card AMIGO Anniversary specials (Dragon, Fairy, Bomb, Werewolf, Juggler 7.5, Cloud 9.75, Shapeshifter), hidden bidding, Screw the Dealer |

Full rules, deck breakdowns, configurable rule knobs, and built-in presets: **[Game Catalog & Rules](docs/wiki/Game-Catalog-and-Rules.md)**.

---

## Downloads (Latest Release)

Prebuilt, self-contained binaries with the **Leptos WASM web client already embedded** are built automatically via GitHub Actions on every version tag (`v*`):

| Platform | TV Host (Bevy 3D + Server) | Headless Server (CLI / Zero-GPU) | Notes |
| :--- | :--- | :--- | :--- |
| **Windows (`x86_64`)** | [`windows-x86_64-tv.zip`](https://github.com/patrickdomnick/offline-gaming/releases/latest) | [`windows-x86_64-headless.zip`](https://github.com/patrickdomnick/offline-gaming/releases/latest) | PBR + Contact Shadows + optional Solari path tracing |
| **macOS (`arm64` Apple Silicon)** | [`macos-arm64-tv.tar.gz`](https://github.com/patrickdomnick/offline-gaming/releases/latest) | [`macos-arm64-headless.tar.gz`](https://github.com/patrickdomnick/offline-gaming/releases/latest) | Metal renderer + optional Solari path tracing |
| **Linux (`x86_64`)** | [`linux-x86_64-tv.tar.gz`](https://github.com/patrickdomnick/offline-gaming/releases/latest) | [`linux-x86_64-headless.tar.gz`](https://github.com/patrickdomnick/offline-gaming/releases/latest) | Vulkan (X11/Wayland) + optional Solari path tracing |

All releases include a combined [`SHA256SUMS.txt`](https://github.com/patrickdomnick/offline-gaming/releases/latest):

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

Pass `--packs-dir ./packs` to either `host-tv` or `host-headless` to load custom zero-code Visual Packs from disk (defaults to `<data_dir>/packs`, or your OS config directory).

---

## Screenshots (Captured in Headless Chromium E2E)

| TV Stage Lobby (QR + Rules) | Phone Host Lobby & Custom Presets | Active TV Stage (`/tv`) |
| :---: | :---: | :---: |
| ![TV Lobby](docs/reports/screenshots/03-tv-lobby-players.png) | ![Phone Host Lobby](docs/reports/screenshots/02-phone-host-lobby.png) | ![TV Active Game](docs/reports/screenshots/06-tv-active-game.png) |

| Phone Active Table (Self-Sufficient) | Hold-to-Peek Strict Memory | TV Final Showdown & Podium |
| :---: | :---: | :---: |
| ![Phone Active Table](docs/reports/screenshots/05-phone-active-table.png) | ![Hold to Peek](docs/reports/screenshots/04-phone-hold-peek.png) | ![TV Round Podium](docs/reports/screenshots/07-tv-round-podium.png) |

---

## Highlights

- **100% Pure Rust, Single Workspace**: Shared domain types, protocol, rules, and all 8 game modules compile seamlessly to native desktop (`Windows`, `macOS`, `Linux`), headless CLI, and single-threaded browser **WebAssembly** (`client-web`).
- **Zero-Internet Plain-HTTP LAN Architecture**:
  - Same-origin `http://<lan-ip>:<port>` + `ws://<lan-ip>:<port>/ws` avoids Mixed Content errors, certificate warnings, and Chrome Local Network Access prompts.
  - Zero external CDNs, zero Google Fonts, zero `SharedArrayBuffer`, zero WebGPU dependency — works out of the box on iOS Safari and Android Chrome.
  - Built-in **mDNS** beacon (`http://play.local:<port>` + `_offlinegaming._tcp.local.`) paired with a high-contrast QR code fallback.
- **Zero-Code Visual Packs & Modding**:
  - Reskin any or all 8 games with custom card artwork (**250** documented `card_key` slots), backdrops, theme palettes, local `.woff2` fonts, sanitized `theme.css`, localized strings, **22** `SfxCue` audio overrides, and bundled read-only presets.
  - Host-only Lobby `.zip` upload, hot-reload, and delete backed by strict server sandboxing (`25 MiB` zip, `64 MiB` extracted, `512` files, path-traversal/symlink/SVG/CSS/hex guards, `nosniff` + `no-cache`).
  - See **[Visual Packs & Modding](docs/wiki/Visual-Packs-and-Modding.md)**.
- **Data-Driven Bevy 3D Table Renderer (`TableSceneSpec`)**:
  - Every `GameModule` projects a universal `TableSceneSpec` (`Row`, `Grid`, `Fan`, `Stack` layouts, banners, podiums) rendered by Bevy `0.20.1` with graphics tiers (`Low` / `Medium` / `High` PBR + Contact Shadows + **Experimental Bevy Solari Path Tracing** behind `--features solari`) and live Visual Pack texture/felt/spotlight overrides.
- **Host Controls, AI Bots, Spectators (`MAX_ROOM_SEATS = 8`) & Rule Presets**:
  - First phone to join becomes Host (with handoff to any player and direct TV PC keyboard/mouse/gamepad controls).
  - Seamless `localStorage` `session_token` reconnection after refresh or screen lock.
  - AI bots across all 8 games for solo testing, filling seats, or replacing disconnected players.
  - Automatic Spectator demotion (bots trimmed first, then non-host humans from the back) when switching to a smaller-cap game, and automatic promotion in join order when switching to a larger-cap game or returning to the lobby.
  - Schema-driven rule editors with built-in presets per game plus locally persisted custom presets (`presets.json`).
- **Verified Headless End-to-End & Security Hardened**:
  - Deterministic unit & fuzz suites across all 8 game crates (zero deadlocks, zero hidden-card leaks, exact card conservation) plus Visual Pack sandboxing tests.
  - Multi-browser headless Chrome Playwright E2E test suite verifying zero console/external-network errors.
  - CodeQL (`rust`, `javascript-typescript`, `actions`), `cargo-deny`, `cargo-audit`, Dependabot (7-day cooldown + CI-gated minor/patch auto-merge), SHA-pinned GitHub Actions, Release Please, and cross-platform binary builds.

---

## Architecture

| Crate / Path | Role |
| :--- | :--- |
| [`crates/platform-core`](crates/platform-core) | WASM-safe wire protocol (`ClientMsg` / `ServerMsg`), `TableSceneSpec`, `VisualPack*` structs, `GameModule` trait, `RuleFieldSchema` & `RulePreset`, `MAX_ROOM_SEATS = 8`, avatars, **22** `SfxCue`s |
| [`crates/game-cabo`](crates/game-cabo) | CABO (2nd Edition) (`cabo`, 2–4p, 52 cards, 15 `card_key`s) |
| [`crates/game-uno`](crates/game-uno) | UNO (`uno`, 2–8p, 108 cards, 55 `card_key`s) |
| [`crates/game-flip7`](crates/game-flip7) | Flip 7 (`flip7`, 2–8p, 94 cards, 23 `card_key`s) |
| [`crates/game-flip7-vengeance`](crates/game-flip7-vengeance) | Flip 7: With a Vengeance (`flip7-vengeance`, 2–8p, 108 cards, 28 `card_key`s) |
| [`crates/game-nope`](crates/game-nope) | NOPE! (`nope`, 2–6p, 104/92 cards, 37 `card_key`s) |
| [`crates/game-skyjo`](crates/game-skyjo) | Skyjo (`skyjo`, 2–8p, 150 cards, 16 `card_key`s) |
| [`crates/game-exploding-kittens`](crates/game-exploding-kittens) | Exploding Kittens (`exploding-kittens`, 2–8p, Base/Party Pack, 14 `card_key`s) |
| [`crates/game-wizard`](crates/game-wizard) | Wizard (`wizard`, 3–6p, 60/67 cards, 62 `card_key`s) |
| [`crates/server`](crates/server) | Reusable Axum + Tokio HTTP/WS server, `GameRegistry`, sandboxed `PackStore` (`/api/packs/*`, `/packs/*`), mDNS, SVG/terminal QR, `PresetStore`, bot loop, `rust-embed` web assets, sync `ThreadedServer` wrapper |
| [`crates/host-headless`](crates/host-headless) | Minimal zero-GPU CLI host (`--data-dir`, `--packs-dir`, `--web-dir`, terminal QR + `READY` line) |
| [`crates/client-web`](crates/client-web) | 100% Rust **Leptos 0.8 CSR** single-threaded WASM client (`/` Phone Controller + `/tv` Stage Mirror + Host Visual Pack Manager + 22 Web Audio SFX cues) |
| [`crates/host-tv`](crates/host-tv) | **Bevy 0.20.1** 3D PlayLink TV Host (`--packs-dir`, data-driven `TableSceneSpec` renderer, PBR + Contact Shadows, optional `--features solari` path tracing, live QR texture, `--headless` ECS mode) |

See [`docs/REPO_MAP.md`](docs/REPO_MAP.md), [`docs/adr/`](docs/adr/), and the [Wiki](https://github.com/patrickdomnick/offline-gaming/wiki) (`docs/wiki/` mirror) for deep architectural notes.

---

## Quickstart

### Run from Source (Fast Developer Loop)

The workspace `default-members` exclude `host-tv` and `client-web` so everyday logic/server iteration runs quickly:

```bash
# 1. One-time setup (wasm32 target, prebuilt wasm-bindgen-cli, cargo-deny, playwright-core)
make setup

# 2. Fast verification (6 contract checks + fmt + clippy + core/8 games/server tests)
make verify-fast

# 3. Build embedded Leptos WASM bundle & run headless host (with optional Visual Packs dir)
make build-web
make run-headless
# or: cargo run --release -p host-headless -- --packs-dir ./packs

# 4. Run the Bevy 3D TV host (add --features solari for experimental path tracing)
make run-tv
# make run-tv-solari
```

### Full End-to-End Verification (Zero GPU Required)

```bash
make verify-full
```

Runs `verify-fast`, builds the WASM bundle, executes headless Bevy ECS tests & `--features solari` check, runs multi-browser headless Chrome E2E (`tests/e2e/run-e2e.mjs`), refreshes screenshots in `docs/reports/screenshots/`, and runs `cargo-deny`.

Latest verification report: [`docs/reports/milestone-2-verification.md`](docs/reports/milestone-2-verification.md).

---

## Documentation & Community

- **Wiki**: [Home](docs/wiki/Home.md) · [Getting Started](docs/wiki/Getting-Started.md) · [Game Catalog & Rules](docs/wiki/Game-Catalog-and-Rules.md) · [CABO Rules & Presets](docs/wiki/CABO-Rules-and-Presets.md) · [Visual Packs & Modding](docs/wiki/Visual-Packs-and-Modding.md) · [Architecture & Adding Games](docs/wiki/Architecture-and-Adding-Games.md) · [Graphics & Raytracing](docs/wiki/Graphics-and-Raytracing.md) · [Testing & CI](docs/wiki/Testing-and-CI.md)
- **Contributing**: [`CONTRIBUTING.md`](CONTRIBUTING.md)
- **Security Policy**: [`SECURITY.md`](SECURITY.md)
- **Changelog**: [`CHANGELOG.md`](CHANGELOG.md)

## Roadmap

- **Next**: **Android Host App** (embedding `crates/server` with `LocalOnlyHotspot` 2-QR Wi-Fi onboarding) and **iOS Host App** (existing Wi-Fi / travel router hosting), plus optional tiny native mDNS auto-discovery companion app and community Visual Pack showcase.

## License

[MIT](LICENSE) © 2027 Patrick Domnick
