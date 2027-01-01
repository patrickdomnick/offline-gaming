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

One host machine (a laptop/PC connected to a TV, or a future Android/iOS host app) runs a single self-contained Rust binary that serves both the **TV stage** and a tiny **Leptos WebAssembly (`276 KB` gzipped)** mobile web client straight over LAN HTTP + WebSockets. Friends join your Wi-Fi, scan **one QR code**, and play immediately on their phones — with full table visibility so games remain playable even without seeing the TV.

First playable title: **CABO (Second Edition)** — with pluggable `GameModule` architecture ready for **UNO**, **Skyjo**, **Flip 7**, and trivia/PlayLink games.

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

*(Need a build before the first tagged release? Grab the latest archives directly from the [Release Binaries workflow](https://github.com/patrickdomnick/offline-gaming/actions/workflows/release-binaries.yml) artifacts, or run from source below.)*

---

## Screenshots (Captured in Headless Chromium E2E)

| TV Stage Lobby (QR + Rules) | Phone Host Lobby & Custom Presets | Active TV Stage (`/tv`) |
| :---: | :---: | :---: |
| ![TV Lobby](docs/reports/screenshots/03-tv-lobby-players.png) | ![Phone Host Lobby](docs/reports/screenshots/02-phone-host-lobby.png) | ![TV Active Game](docs/reports/screenshots/06-tv-active-game.png) |

| Phone Active Table (Self-Sufficient) | Hold-to-Peek Strict Memory | TV Final Showdown & Podium |
| :---: | :---: | :---: |
| ![Phone Active Table](docs/reports/screenshots/05-phone-active-table.png) | ![Hold to Peek](docs/reports/screenshots/04-phone-hold-peek.png) | ![TV Round Podium](docs/reports/screenshots/07-tv-round-podium.png) |

---

## Highlights (Milestones 1 & 2)

- **100% Pure Rust, Single Workspace**: Shared domain types, protocol, rules, and game logic compile seamlessly to native desktop (`Windows`, `macOS`, `Linux`), headless CLI, and single-threaded browser **WebAssembly** (`client-web`).
- **Zero-Internet Plain-HTTP LAN Architecture**:
  - Same-origin `http://<lan-ip>:<port>` + `ws://<lan-ip>:<port>/ws` avoids Mixed Content errors, certificate warnings, and Chrome Local Network Access prompts.
  - Zero external CDNs, zero Google Fonts, zero `SharedArrayBuffer`, zero WebGPU dependency — works out of the box on iOS Safari and Android Chrome.
  - Built-in **mDNS** beacon (`http://play.local:<port>` + `_offlinegaming._tcp.local.`) ready for a future native auto-discovery companion app, paired with a high-contrast QR code fallback.
- **CABO (Second Edition) — Complete Ruleset & Strict Memory**:
  - Exact 52-card deck (`0`×2, `1–12`×4, `13`×2), 2–4 players, initial 2-card peek, discard-drawn cards stay face-up, multi-card matching exchanges + 2-card/3-card mismatch penalties, abilities (`7–8` Peek, `9–10` Spy, `11–12` blind Swap), CABO final round & failure penalty, Kamikaze (`12-12-13-13`), and exact `100 → 50` score reset.
  - **Anti-shoulder-surfing strict physical memory**: peeked/spied cards arrive as one-shot `PrivateReveal` events, render only while holding **Hold to Reveal**, vanish immediately on release/dismiss, and are never persisted or resent on reconnect.
- **Host Controls, AI Bots, Spectators & Rule Presets**:
  - First phone to join automatically becomes Host (with handoff to any player and direct TV PC keyboard/mouse controls).
  - Seamless `localStorage` `session_token` reconnection after refresh or screen lock.
  - Imperfect-memory AI bots (`Echo`, etc.) for solo testing, filling seats, or taking over disconnected players.
  - Late joiners enter as **Spectators** and auto-promote to Players when returning to the lobby.
  - **Schema-driven rule editor** with 4 built-in presets (`Official CABO 2nd Edition`, `Quick Party`, `3-Round Showdown`, `High Stakes`) plus **locally persisted custom presets** (`presets.json`).
- **PlayLink Game-Show Studio Visuals & Synthesized Audio**:
  - Bright indigo/cyan/magenta/gold spotlight aesthetic shared across both the **Bevy 3D TV host** and the **Leptos WASM web client** (`/` phone + `/tv` browser mirror).
  - Graphics tiers (`Low` / `Medium` / `High` PBR + Contact Shadows + **Experimental Bevy Solari Path Tracing** behind `--features solari`) with automatic GPU capability detection and safe fallback.
  - Zero-asset **Web Audio API** sound synthesizer covering all 11 `SfxCue` events.
- **Verified Headless End-to-End & Security Hardened**:
  - `500`-game deterministic bot fuzz (`322,910` actions, zero deadlocks, zero hidden-card leaks, 52-card conservation).
  - Multi-browser headless Chrome Playwright E2E test suite verifying TV + 3 phones + bot + spectator + reload reconnect + host handoff + custom presets + zero console/external-network errors.
  - CodeQL (`rust`, `javascript-typescript`, `actions`), `cargo-deny`, `cargo-audit`, Dependabot (7-day cooldown + CI-gated minor/patch auto-merge), SHA-pinned GitHub Actions, Release Please, and cross-platform binary builds.

---

## Architecture

| Crate / Path | Role |
| :--- | :--- |
| [`crates/platform-core`](crates/platform-core) | WASM-safe wire protocol (`ClientMsg` / `ServerMsg`), room/host/spectator models, `GameModule` trait, schema-driven `RuleFieldSchema` & `RulePreset`, avatar catalog, `SfxCue` |
| [`crates/game-cabo`](crates/game-cabo) | Deterministic CABO (2nd Edition) engine, 4 built-in presets, imperfect-memory AI bot, unit + 500-game fuzz tests |
| [`crates/server`](crates/server) | Reusable headless Axum + Tokio HTTP/WS server, mDNS beacon, SVG & terminal QR generator, `PresetStore`, bot loop, `rust-embed` web assets, sync `ThreadedServer` wrapper (ready for future Android/iOS host FFI) |
| [`crates/host-headless`](crates/host-headless) | Minimal zero-GPU CLI host binary (prints terminal QR + machine-readable `READY` line for CI E2E & servers) |
| [`crates/client-web`](crates/client-web) | 100% Rust **Leptos 0.8 CSR** single-threaded WASM client (`/` Phone Controller + `/tv` Stage Mirror + Web Audio SFX) |
| [`crates/host-tv`](crates/host-tv) | **Bevy 0.20.1** 3D PlayLink TV Host (DX12/Vulkan/Metal, PBR + Contact Shadows, optional `--features solari` path tracing, live QR texture, `--headless` ECS mode) |

See [`docs/REPO_MAP.md`](docs/REPO_MAP.md), [`docs/adr/`](docs/adr/), and the [Wiki](https://github.com/patrickdomnick/offline-gaming/wiki) (`docs/wiki/` mirror) for deep architectural notes.

---

## Quickstart

### Run from Source (Fast Developer Loop)

The workspace `default-members` exclude `host-tv` and `client-web` so everyday logic/server iteration runs in seconds:

```bash
# 1. One-time setup (wasm32 target, prebuilt wasm-bindgen-cli, cargo-deny, playwright-core)
make setup

# 2. Fast verification (<10s warm: contracts + fmt + clippy + core/cabo/server tests)
make verify-fast

# 3. Build embedded Leptos WASM bundle (276 KB gzipped) & run headless host
make build-web
make run-headless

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

- **Wiki**: [Home](docs/wiki/Home.md) · [Getting Started](docs/wiki/Getting-Started.md) · [CABO Rules & Presets](docs/wiki/CABO-Rules-and-Presets.md) · [Architecture & Adding Games](docs/wiki/Architecture-and-Adding-Games.md) · [Graphics & Raytracing](docs/wiki/Graphics-and-Raytracing.md) · [Testing & CI](docs/wiki/Testing-and-CI.md)
- **Contributing**: [`CONTRIBUTING.md`](CONTRIBUTING.md)
- **Security Policy**: [`SECURITY.md`](SECURITY.md)
- **Changelog**: [`CHANGELOG.md`](CHANGELOG.md)

## Roadmap

- **Milestone 3**: Additional pluggable game modules — **UNO**, **Skyjo**, and **Flip 7** — reusing the schema-driven rule editor & studio UI.
- **Milestone 4**: **Android Host App** (embedding `crates/server` with `LocalOnlyHotspot` 2-QR Wi-Fi onboarding) and **iOS Host App** (existing Wi-Fi / travel router hosting), plus optional tiny native mDNS auto-discovery companion app.

## License

[MIT](LICENSE) © 2027 Patrick Domnick
