# ADR 0001: 100% Rust Workspace — Bevy 3D TV + Leptos Single-Threaded WASM + Axum Server

- **Status:** Accepted
- **Date:** 2027-01-01

## Context

**offline-gaming** is a PlayLink-inspired, completely offline living-room party game platform where a TV/laptop hosts a rich 3D table stage and guests join instantly from their own phone browsers with **zero app install** and **zero internet access**.

Key goals:
1. One authoritative game engine and protocol shared across TV, headless server, and phone UI.
2. Pluggable multi-game architecture (`game-cabo` first, followed by `game-uno`, `game-skyjo`, `game-flip7`, and future native mobile hosts).
3. Instant phone startup over plain LAN HTTP without demanding COOP/COEP headers, `SharedArrayBuffer`, or WebGPU support.
4. Tactile 3D visuals on desktop TVs (including optional hardware path tracing) packaged as a single self-contained binary per OS.

## Decision

Build the entire platform as a single Rust Cargo workspace (`edition = "2024"`):

1. **`platform-core`**: Shared strongly-typed `GameModule` trait, schema-driven rule engine (`RuleFieldSchema` / `RulePreset`), wire protocol (`ClientMsg` / `ServerMsg` / `TvSnapshot`), and PlayLink avatar catalog.
2. **`game-*` crates (`game-cabo`, etc.)**: Pure deterministic game rules and bot AI implementing `GameModule`, with strict server-side projection stripping hidden state.
3. **`offline-gaming-server` (`crates/server`)**: Reusable Axum (`0.8.9`) HTTP + WebSocket server embedding the compiled web bundle via `rust-embed` (`8.14.0`). Runs identically standalone inside `host-headless` or in-process inside `host-tv` (and future Android/iOS host wrappers).
4. **`client-web` (`crates/client-web`)**: Single-threaded Leptos (`0.8.24`, CSR) compiled to `wasm32-unknown-unknown` with `wasm-bindgen` pinned to `=0.2.132`. Uses plain HTML/CSS/SVG + Web Audio API — zero external CDNs, zero JS framework runtime churn, zero `SharedArrayBuffer`, zero `navigator.gpu`.
5. **`host-tv` (`crates/host-tv`)**: Bevy (`0.20.1`) 3D desktop TV host with feature-gated `desktop-audio`, `gamepad`, and experimental `solari` raytracing/path-tracing.

## Consequences

### Positive
- End-to-end compile-time type safety across protocol, rules, server, TV host, and phone UI.
- Single-binary distribution for `host-tv` and `host-headless` with embedded WASM frontend.
- Phones load a compact single-threaded WASM bundle immediately over plain `http://<lan-ip>:<port>` with no special security headers or app-store friction.
- Adding a new game only touches a new `crates/game-<id>` crate, server registration, and controller/stage views.

### Trade-offs
- Full Bevy compilation is heavy on cold builds; mitigated via `default-members` exclusion in `Cargo.toml`, `Swatinem/rust-cache` in CI, and `[profile.dev.package."*"] opt-level = 2`.
- `wasm-bindgen` must be pinned identically in `Cargo.toml`, `scripts/setup-tools.sh`, and CI workflows (`0.2.132`) so prebuilt `wasm-bindgen-cli` matches the crate version.
