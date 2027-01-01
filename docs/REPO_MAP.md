# Repository Map

Quick crate-by-crate and directory ownership map for **offline-gaming**.

## Workspace Crates (`crates/`)

| Crate | Package Name | Default Member | Purpose |
| ----- | ------------ | -------------- | ------- |
| `crates/platform-core` | `platform-core` | Yes | Zero-IO shared domain contracts: `GameModule` trait, `GameEvent` / `PrivateRevealEvent`, `PlayerId` / `SessionToken` / `RoomCode`, PlayLink `AVATAR_CATALOG`, `ClientMsg` / `ServerMsg` / `TvSnapshot` / `HostCommand`, and schema-driven `RuleFieldSchema` / `RulePreset` validation. |
| `crates/game-cabo` | `game-cabo` | Yes | Official 2nd Edition CABO implementation of `GameModule`: deck composition, turn phases, Peek/Spy/Swap abilities, Kamikaze, exact `100 → 50` reset, strict memory projection (`project_for_player` / `project_for_tv`), configurable rule schema, built-in presets, bots, and deterministic fuzz tests. |
| `crates/server` | `offline-gaming-server` | Yes | Reusable in-process & standalone Axum HTTP + WebSocket room server: embeds `web-dist/` via `rust-embed`, generates offline SVG QR codes, advertises mDNS (`.local` + `_offlinegaming._tcp.local.`), manages lobby/seats/reconnection/custom presets, drives bot turns, and delivers `TvSnapshot` updates to desktop hosts. |
| `crates/host-headless` | `host-headless` | Yes | Lightweight CLI host running `offline-gaming-server` without a GPU or window. Used for fast dev loops, Linux/Raspberry Pi party boxes, and headless Chromium E2E testing. |
| `crates/client-web` | `client-web` | No (WASM) | Single-threaded Leptos (`0.8.24`, CSR) WASM phone controller + optional `/tv` browser mirror. Synthesizes Web Audio cues, uses zero external CDNs/URLs, no `SharedArrayBuffer`, no `navigator.gpu`, and no `serviceWorker`. |
| `crates/host-tv` | `host-tv` | No (Bevy) | Desktop 3D living-room TV host built with Bevy (`0.20.1`). Hosts `offline-gaming-server` in-process, renders the PlayLink-style 3D table stage (Low/Medium/High PBR + optional experimental `solari` raytracing), and supports optional `desktop-audio` and `gamepad` features. |

> **Why `default-members` skips `client-web` and `host-tv`:** Running `cargo test` and `cargo clippy` stays sub-second to a few seconds during daily development without compiling Bevy or `wasm32-unknown-unknown`.

## Key Top-Level Paths

| Path | Ownership / Purpose |
| ---- | ------------------- |
| `.github/workflows/` | SHA-pinned CI (`ci.yml`), CodeQL (`codeql.yml`), supply-chain (`security.yml`), Dependabot auto-merge, Release Please, and cross-platform `release-binaries.yml`. |
| `.github/ISSUE_TEMPLATE/` | Structured bug/feature forms and `config.yml`. |
| `scripts/setup-tools.sh` | Installs `wasm32-unknown-unknown`, prebuilt `wasm-bindgen-cli` (`0.2.132`), `cargo-deny` (`0.22.3`), and `playwright-core`. |
| `scripts/build-web.sh` | Builds `crates/client-web` in `wasm-release` profile and outputs to `crates/server/web-dist/`. |
| `scripts/check-contracts.mjs` | <100 ms guard for offline URLs, forbidden browser APIs, workflow SHA pinning, Release Please version sync, and wiki sidebar links. |
| `scripts/check-conventional-commit.mjs` | PR title validator for Conventional Commits. |
| `scripts/classify-dependabot-pr.mjs` | Classifies Dependabot PRs to auto-merge minor/patch/security and hold major or pinned `wasm-bindgen` bumps. |
| `scripts/publish-wiki.sh` | Syncs `docs/wiki/*.md` to the GitHub Wiki repository. |
| `docs/adr/` | Architecture Decision Records explaining major technical choices. |
| `docs/specs/` | Living platform, game-rule, and verification specifications. |
| `docs/wiki/` | Source of truth for the GitHub Wiki (mirrored via `scripts/publish-wiki.sh`). |
| `tests/e2e/` | Playwright Chromium headless E2E playtests (reusing system Chrome). |
| `deny.toml` | `cargo-deny` v2 configuration (advisories, permissive license allow-list, bans, sources). |
| `Makefile` | Single-entry targets (`setup`, `verify-fast`, `verify-full`, `dev`, `run-tv`, `run-tv-solari`, `e2e`, `audit`, `contracts`, `clean`). |
