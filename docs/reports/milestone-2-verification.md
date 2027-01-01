# Milestone 2 Verification & Evidence Report

**Date**: 2027-01-01
**Repository**: [`patrickdomnick/offline-gaming`](https://github.com/patrickdomnick/offline-gaming)
**Toolchain**: Rust `1.100.0`, `wasm-bindgen 0.2.132`, `cargo-deny 0.22.3`, Node `22`, Google Chrome `158.0.8127.36` (headless, zero GPU)

## Executive Summary

All **Milestone 1** (core loop: shared Rust workspace, headless server, Leptos WASM client, Bevy 3D TV host, CABO 2nd Edition end-to-end) and **Milestone 2** (imperfect-memory AI bots, late-join spectators, custom rule presets persistence, Web Audio SFX, optional Bevy Solari experimental path tracing, full headless E2E suite, supply-chain security, Release Please, cross-platform binary workflows, Wiki mirror) verification gates passed cleanly with **zero warnings** and **zero external network requests**.

---

## Verification Matrix

| Gate | Command | Result | Key Metrics |
| :--- | :--- | :--- | :--- |
| **Repository Contracts** | `node scripts/check-contracts.mjs` | **PASS** | `21.5 ms`, 5/5 checks (offline URLs, forbidden APIs, 33/33 SHA-pinned Actions across 6 workflows, Release Please version sync, 6 Wiki sidebar links) |
| **Dependabot Classifier** | `node scripts/classify-dependabot-pr.mjs --self-test` | **PASS** | 5/5 cases (merges minor/patch, holds major & pinned `wasm-bindgen`) |
| **Formatting** | `cargo fmt --all -- --check` | **PASS** | 0 diffs across 6 crates |
| **Workspace Clippy** | `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings, 0 errors across all 6 crates (native) |
| **WASM Clippy** | `cargo clippy -p client-web --target wasm32-unknown-unknown -- -D warnings` | **PASS** | 0 warnings, 0 errors |
| **Core Unit Tests** | `cargo test -p platform-core` | **PASS** | `1/1` passed (schema validation for Int/Bool/Enum) |
| **CABO Engine + Fuzz** | `cargo test -p game-cabo` | **PASS** | `13/13` passed incl. **500-game deterministic bot fuzz** |
| **Server + WS E2E Tests** | `cargo test -p offline-gaming-server -p host-headless` | **PASS** | `5/5` passed (HTTP, traversal/404, preset persistence, multi-client WS privacy/reconnect/spectator/handoff/match, `ThreadedServer`) |
| **Bevy 3D TV Headless ECS** | `cargo test -p host-tv` | **PASS** | `5/5` passed (`MinimalPlugins` ECS phase transitions, QR rasterizer, GPU/Solari fallback logic) |
| **Bevy Solari Path Tracing** | `cargo check -p host-tv --features solari` | **PASS** | 0 errors/warnings (`bevy_solari 0.20.1`, runtime fallback tested) |
| **Leptos WASM Build** | `bash scripts/build-web.sh` | **PASS** | `936 KB` raw / **`276 KB` gzipped** (`<= 2500 KB` budget) |
| **Headless Chrome E2E** | `node tests/e2e/run-e2e.mjs` | **PASS** | **12/12 checks**, **8 real screenshots**, **0 console errors**, **0 external requests** |
| **Supply-Chain Security** | `cargo-deny check advisories licenses bans sources` | **PASS** | `advisories ok, bans ok, licenses ok, sources ok` |

---

## 500-Game Deterministic CABO Bot Fuzz Metrics

Executed by `crates/game-cabo/tests/cabo_engine_tests.rs` across 2–4 players and all 4 built-in presets (`official-2nd-ed`, `quick-party`, `three-round-blitz`, `high-stakes`), asserting **52-card conservation**, **zero hidden-card or drawn-card leaks**, **serde round-trips**, and **match termination** on every single action:

| Metric | Value |
| :--- | ---: |
| Simulated Matches | `500` |
| Rounds Played | `4,550` |
| Total Actions Validated | `322,910` |
| CABO Calls | `4,307` |
| Successful CABO Calls | `3,347` (`77.7%`) |
| Failed CABO Calls (`+penalty`) | `960` |
| Exact Score Resets (`100→50` / `150→75`) | `29` |
| Deck Depletions | `322` |
| Max Rounds / Max Actions in a Match | `31` / `1,732` |

**Bug caught & fixed by fuzzing**: Prevented an infinite equal-rank `DrawDiscard` loop between two bots trading identical low cards by requiring `v >= 6 && v > top` when drawing from the discard pile.

---

## Headless Multi-Browser E2E Results (`tests/e2e/cabo-e2e.spec.mjs`)

Spawned compiled `host-headless` on an ephemeral port (`127.0.0.1`) with real Google Chrome `158` driving **4 isolated browser contexts** (`TV 1280×720` + `Alice`, `Bob`, `Charlie` phones `390×844` touch):

1. `api_health_ok` — `/api/health` returned `200 ok`.
2. `tv_lobby_qr_ok` — `/tv` rendered PlayLink lobby, room code, and inline SVG QR code.
3. `auto_host_first_phone_ok` — First phone (`Alice`) received Host controls automatically; `Bob` did not.
4. `rule_editor_and_custom_preset_ok` — Switching `end_mode` to `fixed_rounds` hid `target_score`, set rounds to `1`, saved custom preset `CI 1-Round Blitz`, and verified persistence via `GET /api/presets`.
5. `add_bot_ok` — Added AI bot (`Echo`) cleanly to room (3/4 seats).
6. `strict_hold_to_peek_ok` — Both humans peeked 2 initial cards via Hold-to-Reveal (`pointerdown` reveals rank/ability, `pointerup` hides immediately, `Got It (Hide)` clears modal with `.card-back` and zero `.card-face` elements left behind).
7. `spectator_late_join_ok` — `Charlie` joining mid-game entered directly as `SPECTATOR` with zero action buttons.
8. `session_token_reconnect_ok` — `Bob` reloaded mid-game and seamlessly restored his active seat via `localStorage` `session_token` with zero leaked `PrivateReveal`.
9. `full_cabo_match_completed_ok` — Completed full CABO round with human turns, CABO call, bot auto-play, and accurate fail penalty scoring (`RoundEnd` / `GameOver` podium visible on all 4 screens).
10. `spectator_promoted_ok` — Returning to lobby automatically promoted `Charlie` from Spectator to Player.
11. `host_handoff_ok` — `Alice` handed off Host role to `Bob`; `Bob` gained and `Alice` lost Host controls.
12. `zero_console_errors_and_zero_external_requests` — **0** console/page errors, **0** external HTTP/WS requests.

### Bugs Caught & Fixed by Headless E2E
1. **Leptos RSX bare angle-bracket bug (`components.rs`)**: `disabled=move || current.get() >= max` was parsed by `view!` as closing the `<button>` tag early, causing the `+` stepper click handler to execute during render and spam `update_rules`. Fixed by extracting `is_min` / `is_max` closures and memoizing `is_host` / `is_spectator` / `active_descriptor` in `phone_view.rs`.
2. **Offline `/favicon.ico` 404 (`index.html`)**: Added an inline `data:image/svg+xml` favicon so browsers produce zero 404 console errors offline.
3. **Visual polish (`phone_view.rs`, `tv_view.rs`, `components.rs`, `style.css`)**: Singularized `"1 Round"` vs `"N Rounds"`, hid the stale remaining-turns CABO alert banner during `RoundEnd`/`GameOver`, and hid `.card-corner-br` on `.card-xs` summary cards to prevent pip/icon overlap.

---

## Visual Evidence (Real Headless Chrome Screenshots)

### TV Stage Lobby (Initial QR)
![TV Stage Lobby](screenshots/01-tv-lobby.png)

### TV Stage Lobby (Players, Bot & Custom Rules)
![TV Lobby Players](screenshots/03-tv-lobby-players.png)

### Mobile Host Lobby & Saved Custom Preset (`390×844`)
![Phone Host Lobby](screenshots/02-phone-host-lobby.png)

### Strict Hold-to-Peek Reveal Modal (`390×844`)
![Phone Hold to Peek](screenshots/04-phone-hold-peek.png)

### Self-Sufficient Mobile Active Table (`390×844`)
![Phone Active Table](screenshots/05-phone-active-table.png)

### Active TV Stage (`1280×720`)
![TV Active Game](screenshots/06-tv-active-game.png)

### TV Final Showdown & Podium (`1280×720`)
![TV Round Podium](screenshots/07-tv-round-podium.png)

### Mobile Round Summary & Standings (`390×844`)
![Phone Round Summary](screenshots/08-phone-round-summary.png)

---

## WASM Bundle & Offline Audit

| Artifact | Raw Size | Gzip Size (`-9`) | Budget |
| :--- | ---: | ---: | ---: |
| `crates/server/web-dist/pkg/client_web_bg.wasm` | `958,204 B` (`936 KB`) | `281,864 B` (`276 KB`) | `<= 2,500 KB` gzipped |
| `crates/server/web-dist/pkg/client_web.js` | `~45 KB` | — | Local embedded |
| `crates/server/web-dist/style.css` | `~39 KB` | — | Local embedded |

All assets are embedded inside both `host-headless` and `host-tv` via `rust-embed` (with runtime `--web-dir` override for fast dev loops).

---

## Notes & Known Hardware Limitations

- **Windowed 3D & Solari Hardware RT**: The cloud Linux verification VM has no physical GPU or display server; `host-tv` was verified via Bevy `MinimalPlugins` headless ECS tests, full native compilation, `clippy`, and `--features solari` compilation. Real-time windowed rendering and Solari path tracing should be smoke-tested on your desktop GPU (NVIDIA/AMD/Apple Silicon).
- **Linux Wayland Feature**: `wayland` is gated behind `host-tv --features wayland` so environments without `libwayland-dev` compile cleanly using X11 (`x11-dl` + `xkbcommon-dl`). Ubuntu CI and release builds install `libwayland-dev`, `libasound2-dev`, `libudev-dev`, and `libvulkan-dev` and build with `--features "wayland,desktop-audio,gamepad,solari"`.
