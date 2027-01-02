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

## Downloads (Ready-to-Run Executables)

Every tagged release (`v*`) publishes self-contained, SHA-256 checksummed binaries with the **Leptos WASM web client already embedded**.

Open the **[Latest Release](https://github.com/patrickdomnick/offline-gaming/releases/latest)** (or **[All Releases](https://github.com/patrickdomnick/offline-gaming/releases)**), expand **Assets**, and pick your platform:

| Platform | 3D TV Host (`Bevy` + Server) | Headless Host (CLI / Zero-GPU) | Launch Command |
| :--- | :--- | :--- | :--- |
| **Windows (`x86_64`)** | `offline-gaming-<ver>-windows-x86_64-tv.zip` | `offline-gaming-<ver>-windows-x86_64-headless.zip` | Extract zip, run `host-tv.exe` or `host-headless.exe` |
| **macOS (`arm64` Apple Silicon)** | `offline-gaming-<ver>-macos-arm64-tv.tar.gz` | `offline-gaming-<ver>-macos-arm64-headless.tar.gz` | Extract tar.gz, run `./host-tv` or `./host-headless` |
| **Linux (`x86_64`)** | `offline-gaming-<ver>-linux-x86_64-tv.tar.gz` | `offline-gaming-<ver>-linux-x86_64-headless.tar.gz` | Extract tar.gz, run `./host-tv` or `./host-headless` |

> **Tip:** Right after a new tag is pushed, GitHub Actions builds all 6 archives (~17 min). While a fresh release is building, grab the previous completed release from [All Releases](https://github.com/patrickdomnick/offline-gaming/releases). On Windows NVIDIA GPUs, set `WGPU_BACKEND=vulkan` and pass `--graphics solari` at startup for experimental Solari path tracing.

Verify downloads with `SHA256SUMS.txt`:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

Pass `--packs-dir ./packs --watch-packs` to either `host-tv` or `host-headless` to load and live-reload zero-code Visual Packs from disk.

---

## Game Catalog (8 Dedicated Pages)

Click any game below for its **dedicated page** with full rules, phone + TV screenshots, configurable rule knobs, built-in presets, and modding slots:

| Game | `GAME_ID` | Players | Highlights |
| :--- | :--- | :---: | :--- |
| **[CABO (2nd Edition)](docs/wiki/Game-CABO.md)** | `cabo` | 2–4 | 52-card strict-memory bluffing, Peek/Spy/Swap, Kamikaze, exact `100 → 50` reset |
| **[UNO](docs/wiki/Game-UNO.md)** | `uno` | 2–8 | 108-card deck, stack `+2`/`+4`, draw-until-playable, 7–0 hand swap, Jump-In, UNO catch penalty |
| **[Flip 7](docs/wiki/Game-Flip-7.md)** | `flip7` | 2–8 | 94-card push-your-luck, `+N`/`×2` modifiers, Freeze, Flip Three, Second Chance |
| **[Flip 7: With a Vengeance](docs/wiki/Game-Flip-7-With-a-Vengeance.md)** | `flip7-vengeance` | 2–8 | 108-card *Voll Fies* edition, Zero Lock, Unlucky 7, Lucky 13, negative scoring, Brutal Mode, sabotage actions |
| **[NOPE!](docs/wiki/Game-NOPE.md)** | `nope` | 2–6 | 104-card (92 basic) reverse-shedding knockout, Reset/Invisible/Nominate actions |
| **[Skyjo](docs/wiki/Game-Skyjo.md)** | `skyjo` | 2–8 | 150-card `3×4` grid, column clears, double opener penalty |
| **[Exploding Kittens](docs/wiki/Game-Exploding-Kittens.md)** | `exploding-kittens` | 2–8 | Auto-scaling Base (56) / Party Pack (6–8p), strict untimed Pass/Nope prompt, combos, secret Defuse insert |
| **[Wizard](docs/wiki/Game-Wizard.md)** | `wizard` | 3–6 | 60-card base / 67-card AMIGO Anniversary specials (Dragon, Fairy, Bomb, Werewolf, Juggler `7.5`, Cloud `9.75`, Shapeshifter), hidden bidding, Screw the Dealer |

Side-by-side overview: **[Game Catalog & Rules](docs/wiki/Game-Catalog-and-Rules.md)**.

---

## Screenshots (All 8 Games + Visual Packs)

Captured automatically by our Playwright E2E suite (phone controller + `/tv` stage mirror):

### Lobby & Zero-Code Visual Packs

| TV Stage Lobby (QR + Rules) | Phone Host Lobby & Custom Presets | Modded Pack — TV (`/tv`) | Modded Pack — Phone |
| :---: | :---: | :---: | :---: |
| ![TV Lobby](docs/reports/screenshots/03-tv-lobby-players.png) | ![Phone Host Lobby](docs/reports/screenshots/02-phone-host-lobby.png) | ![Modded Pack TV](docs/reports/screenshots/10-mod-pack-tv.png) | ![Modded Pack Phone](docs/reports/screenshots/09-mod-pack-phone.png) |

### All 8 Built-In Games

| [CABO](docs/wiki/Game-CABO.md) — TV | [CABO](docs/wiki/Game-CABO.md) — Phone | [CABO](docs/wiki/Game-CABO.md) — Hold-to-Peek | [CABO](docs/wiki/Game-CABO.md) — Podium |
| :---: | :---: | :---: | :---: |
| ![CABO TV](docs/reports/screenshots/06-tv-active-game.png) | ![CABO Phone](docs/reports/screenshots/05-phone-active-table.png) | ![CABO Peek](docs/reports/screenshots/04-phone-hold-peek.png) | ![CABO Podium](docs/reports/screenshots/07-tv-round-podium.png) |

| [UNO](docs/wiki/Game-UNO.md) — TV | [UNO](docs/wiki/Game-UNO.md) — Phone | [Flip 7](docs/wiki/Game-Flip-7.md) — TV | [Flip 7](docs/wiki/Game-Flip-7.md) — Phone |
| :---: | :---: | :---: | :---: |
| ![UNO TV](docs/reports/screenshots/11-uno-tv.png) | ![UNO Phone](docs/reports/screenshots/11-uno-phone.png) | ![Flip 7 TV](docs/reports/screenshots/12-flip7-tv.png) | ![Flip 7 Phone](docs/reports/screenshots/12-flip7-phone.png) |

| [Flip 7: Vengeance](docs/wiki/Game-Flip-7-With-a-Vengeance.md) — TV | [Flip 7: Vengeance](docs/wiki/Game-Flip-7-With-a-Vengeance.md) — Phone | [NOPE!](docs/wiki/Game-NOPE.md) — TV | [NOPE!](docs/wiki/Game-NOPE.md) — Phone |
| :---: | :---: | :---: | :---: |
| ![Flip 7 Vengeance TV](docs/reports/screenshots/13-flip7-vengeance-tv.png) | ![Flip 7 Vengeance Phone](docs/reports/screenshots/13-flip7-vengeance-phone.png) | ![NOPE! TV](docs/reports/screenshots/14-nope-tv.png) | ![NOPE! Phone](docs/reports/screenshots/14-nope-phone.png) |

| [Skyjo](docs/wiki/Game-Skyjo.md) — TV | [Skyjo](docs/wiki/Game-Skyjo.md) — Phone | [Exploding Kittens](docs/wiki/Game-Exploding-Kittens.md) — TV | [Exploding Kittens](docs/wiki/Game-Exploding-Kittens.md) — Phone |
| :---: | :---: | :---: | :---: |
| ![Skyjo TV](docs/reports/screenshots/15-skyjo-tv.png) | ![Skyjo Phone](docs/reports/screenshots/15-skyjo-phone.png) | ![Exploding Kittens TV](docs/reports/screenshots/16-ek-tv.png) | ![Exploding Kittens Phone](docs/reports/screenshots/16-ek-phone.png) |

| [Wizard](docs/wiki/Game-Wizard.md) — TV | [Wizard](docs/wiki/Game-Wizard.md) — Phone |
| :---: | :---: |
| ![Wizard TV](docs/reports/screenshots/17-wizard-tv.png) | ![Wizard Phone](docs/reports/screenshots/17-wizard-phone.png) |

---

## Highlights

- **100% Pure Rust, Single Workspace**: Shared domain types, protocol, rules, and all 8 game modules compile cleanly to native desktop (`Windows`, `macOS`, `Linux`), headless CLI, and single-threaded browser **WebAssembly** (`client-web`).
- **Zero-Internet Plain-HTTP LAN Architecture**:
  - Same-origin `http://<lan-ip>:<port>` + `ws://<lan-ip>:<port>/ws` avoids Mixed Content errors, certificate warnings, and Chrome Local Network Access prompts.
  - Zero external CDNs, zero Google Fonts, zero `SharedArrayBuffer`, zero WebGPU dependency — works out of the box on iOS Safari and Android Chrome.
  - Built-in **mDNS** beacon (`http://play.local:<port>` + `_offlinegaming._tcp.local.`) paired with a high-contrast QR code fallback.
- **Zero-Code Visual Packs & Live Hot Reload**:
  - Reskin any or all 8 games with custom card artwork (**250** documented `card_key` slots), backdrops, theme palettes, local `.woff2` fonts, sanitized `theme.css`, localized strings, **22** `SfxCue` audio overrides, and bundled read-only presets.
  - Host-only Lobby `.zip` upload, `--watch-packs` disk watcher, `F5` reload hotkey in `host-tv`, monotonic revision cache busting (`?v=<rev>` + `CardMaterialCache`), and strict server sandboxing.
  - See **[Visual Packs & Modding](docs/wiki/Visual-Packs-and-Modding.md)**.
- **Data-Driven Bevy 3D Table Renderer (`TableSceneSpec`)**:
  - Every `GameModule` projects a universal `TableSceneSpec` (`Row`, `Grid`, `Fan`, `Stack` layouts, banners, podiums) rendered by Bevy `0.20.1` with graphics tiers (`Low` / `Medium` / `High` PBR + Contact Shadows + **Experimental Bevy Solari Path Tracing** behind `--features solari` / Vulkan).
- **Host Controls, AI Bots, Spectators (`MAX_ROOM_SEATS = 8`) & Rule Presets**:
  - Auto-host, seat handoff, `localStorage` `session_token` reconnection, AI bots across all 8 games, automatic Spectator demote/promote when switching games, and persisted custom rule presets (`presets.json`).
- **Cross-Platform DevX & Security Hardened**:
  - Pure-Rust `cargo xtask` runner (works on Windows PowerShell, macOS, and Linux), `Trunk.toml` live reload, `bacon.toml`, `cargo-nextest` auto-detection, real GPU E2E (`E2E_GPU=1` + `run-tv-gpu-e2e.mjs`), CodeQL, `cargo-deny`, `cargo-audit`, SHA-pinned GitHub Actions, and Release Please.

---

## Architecture

| Crate / Path | Role |
| :--- | :--- |
| [`crates/platform-core`](crates/platform-core) | WASM-safe wire protocol (`ClientMsg` / `ServerMsg`), `TableSceneSpec`, `VisualPack*` structs, `GameModule` trait, `RuleFieldSchema` & `RulePreset`, `MAX_ROOM_SEATS = 8`, avatars, **22** `SfxCue`s |
| [`crates/game-*`](crates/) | All 8 deterministic game modules (`cabo`, `uno`, `flip7`, `flip7-vengeance`, `nope`, `skyjo`, `exploding-kittens`, `wizard`) with `default = ["engine"]` so `client-web` only compiles view/action/rule types |
| [`crates/server`](crates/server) | Reusable Axum + Tokio HTTP/WS server, `GameRegistry`, sandboxed `PackStore` (`/api/packs/*`, `/packs/*`), `--watch-packs`, mDNS, SVG/terminal QR, `PresetStore`, bot loop, `rust-embed` web assets, `ThreadedServer` wrapper |
| [`crates/host-headless`](crates/host-headless) | Minimal zero-GPU CLI host (`--data-dir`, `--packs-dir`, `--watch-packs`, `--web-dir`, terminal QR + `READY` line) |
| [`crates/client-web`](crates/client-web) | 100% Rust **Leptos 0.8 CSR** single-threaded WASM client (`/` Phone Controller + `/tv` Mirror + Visual Pack Manager + 22 Web Audio SFX cues + `Trunk.toml` live reload) |
| [`crates/host-tv`](crates/host-tv) | **Bevy 0.20.1** 3D PlayLink TV Host (`--packs-dir`, `--watch-packs`, `F5` reload, opt-in `dev` `bevy/dynamic_linking`, `desktop-audio`, `gamepad`, `--features solari`, `--screenshot-out` / `--exit-after-frames`) |
| [`crates/xtask`](crates/xtask) | Pure-Rust cross-platform task runner (`setup`, `build-web`, `dev`, `verify-fast`, `verify-full`, `e2e`, `publish-wiki`) |

See [`docs/REPO_MAP.md`](docs/REPO_MAP.md), [`docs/adr/`](docs/adr/), and [`docs/wiki/`](docs/wiki/Home.md) for deep architectural notes.

---

## Quickstart (Cross-Platform via `cargo xtask`)

Works identically on **Windows PowerShell**, **macOS**, and **Linux** (GNU `make` targets are also supported on macOS/Linux):

```bash
# 1. One-time setup (wasm32 target, prebuilt wasm-bindgen-cli 0.2.132, playwright-core)
cargo xtask setup

# 2. Fast verification (6 contracts + Dependabot self-test + fmt + clippy + tests; auto-uses cargo-nextest)
cargo xtask verify-fast

# 3. Live dev loop (auto-launches Trunk live reload on :8081 if installed)
cargo xtask dev --watch-packs
cargo xtask dev --tv --watch-packs     # Fast incremental 3D TV host (dynamic linking)

# 4. Full verification + real GPU E2E (browser + native Bevy 3D host-tv)
cargo xtask verify-full --gpu --tv-gpu
```

Optional local dev tools (auto-detected by `cargo xtask`): **`trunk`**, **`bacon`** (`bacon.toml`), and **`cargo-nextest`**. See [`CONTRIBUTING.md`](CONTRIBUTING.md) for setup details.

---

## Documentation & Wiki

All documentation lives in **`docs/wiki/`** and mirrors to the [GitHub Wiki](https://github.com/patrickdomnick/offline-gaming/wiki):

- **Platform:** [Home](docs/wiki/Home.md) · [Getting Started](docs/wiki/Getting-Started.md) · [Game Catalog & Rules](docs/wiki/Game-Catalog-and-Rules.md) · [Visual Packs & Modding](docs/wiki/Visual-Packs-and-Modding.md) · [Graphics & Raytracing](docs/wiki/Graphics-and-Raytracing.md) · [Architecture & Adding Games](docs/wiki/Architecture-and-Adding-Games.md) · [Testing & CI](docs/wiki/Testing-and-CI.md)
- **Games:** [CABO](docs/wiki/Game-CABO.md) · [UNO](docs/wiki/Game-UNO.md) · [Flip 7](docs/wiki/Game-Flip-7.md) · [Flip 7: With a Vengeance](docs/wiki/Game-Flip-7-With-a-Vengeance.md) · [NOPE!](docs/wiki/Game-NOPE.md) · [Skyjo](docs/wiki/Game-Skyjo.md) · [Exploding Kittens](docs/wiki/Game-Exploding-Kittens.md) · [Wizard](docs/wiki/Game-Wizard.md)
- **Project:** [`CONTRIBUTING.md`](CONTRIBUTING.md) · [`SECURITY.md`](SECURITY.md) · [`CHANGELOG.md`](CHANGELOG.md)

To publish `docs/wiki/` to GitHub Wiki once you initialize the first page on GitHub:

```bash
cargo xtask publish-wiki
```

*(Also runs automatically via `.github/workflows/publish-wiki.yml` on pushes touching `docs/wiki/**`.)*

## License

[MIT](LICENSE) © 2027 Patrick Domnick
