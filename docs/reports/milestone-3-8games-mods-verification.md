# Milestone 3 Verification Report — 8 Games, Zero-Code Visual Packs & Data-Driven 3D TV

Date: 2027-01-02  
Branch: `main` (building on Wave 1 `a00b16e`, Wave 2 `05dceb0`, Wave 3 `6ab5ea6`)

## Summary

Expanded **Offline Gaming Arena** from a single game (`cabo`) to **8 standalone pure-Rust offline LAN card games**, added **zero-code Visual Packs / modding** (sandboxed host-side `.zip` import, hot-reload, delete, per-game asset/theme/font/CSS/audio/string/preset overrides), refactored **`host-tv`** onto a 100% game-agnostic **data-driven Bevy 0.20.1 3D Table Renderer** (`TableSceneSpec`), and verified the entire stack end-to-end with `bash scripts/verify-full.sh` and `cargo-deny`.

## Automated Verification Results (`bash scripts/verify-full.sh`)

| Check | Result | Notes |
| :--- | :---: | :--- |
| `node scripts/check-contracts.mjs` | **6 / 6 PASS** | `offline-urls` (19 files, 0 external URLs), `client-web-apis` (18 files, no forbidden APIs), `workflow-sha-pinning` (33 refs / 6 workflows), `release-please-sync`, `wiki-sidebar-links` (8 pages), `game-catalog-and-mod-docs` (8 crates registered & documented) |
| `node scripts/classify-dependabot-pr.mjs --self-test` | **5 / 5 PASS** | Patch/minor/major/wasm-bindgen-pin/non-dependabot rules |
| `cargo fmt --all -- --check` | **PASS** | Clean formatting across workspace |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings across all crates (fixed `clippy::type_complexity` in `server_integration.rs`) |
| `cargo clippy -p client-web --target wasm32-unknown-unknown -- -D warnings` | **PASS** | 0 warnings |
| `cargo test` (default members) | **117 / 117 PASS** | Breakdown below (all 8 games include 200-game deterministic bot fuzz tests) |
| `cargo test -p host-tv` | **11 / 11 PASS** | Headless `MinimalPlugins` ECS layout, 8-seat ring, Skyjo 4×3 grid, Wizard center trick, `CardMaterialCache` PNG decode/invalidation, theme tint reset |
| `cargo check -p host-tv --features solari` | **PASS** | Hardware raytracing feature gate compiles cleanly |
| `bash scripts/build-web.sh` | **PASS** | `1,999,995 B` (`1,954 KB`) raw, **`530,800 B` (`519 KB`) gzipped** (budget: `<= 2,500 KB`) |
| `node tests/e2e/run-e2e.mjs` | **24 / 24 checks PASS** | 17 screenshots, all 8 games, 25 human turns/actions, 0 console errors, 0 page errors, 0 external requests |
| `cargo-deny check advisories licenses bans sources` | **PASS** | `advisories ok, bans ok, licenses ok, sources ok` (with `zip v9.10.1`) |

### Unit, Integration & Fuzz Test Breakdown (`cargo test`)

| Crate | `GAME_ID` | Passed | Duration |
| :--- | :--- | :---: | :---: |
| `game-cabo` | `cabo` | 13 / 13 | 3.37s |
| `game-exploding-kittens` | `exploding-kittens` | 14 / 14 | 0.69s |
| `game-flip7` | `flip7` | 11 / 11 | 0.21s |
| `game-flip7-vengeance` | `flip7-vengeance` | 16 / 16 | 0.18s |
| `game-nope` | `nope` | 14 / 14 | 0.15s |
| `game-skyjo` | `skyjo` | 13 / 13 | 0.45s |
| `game-uno` | `uno` | 15 / 15 | 1.76s |
| `game-wizard` | `wizard` | 13 / 13 | 0.43s |
| `offline-gaming-server` (unit) | — | 2 / 2 | 0.00s |
| `offline-gaming-server` (`server_integration`) | — | 5 / 5 | 0.76s |
| `platform-core` | — | 1 / 1 | 0.00s |
| `host-tv` | — | 11 / 11 | 0.01s |
| **Total** | **8 games** | **128 / 128** | — |

## Security & Sandboxing Verification

Covered in `crates/server/tests/server_integration.rs::visual_pack_upload_assets_presets_reload_delete_and_security_guards`:
- `403` on missing or non-host `X-Session-Token` for `POST /api/packs/import`, `POST /api/packs/reload`, and `DELETE /api/packs/{id}`.
- `400` on zip path traversal (`../evil.png`), SVG `<script>`, SVG `onload=`, CSS `https://`, and CSS `@import`.
- Valid `.zip` returns `201 Created`, serves exact asset bytes with `x-content-type-options: nosniff` and `cache-control: no-cache`, exposes pack-bundled presets via `GET /api/presets`, reloads cleanly (`200 OK`), and deletes cleanly (`204 No Content`).
- `room_capacity_spectator_demotion_and_promotion` confirms `MAX_ROOM_SEATS = 8`, bot-first trimming and non-host human `Spectator` demotion when switching from `uno` (8 max) to `cabo` (4 max), and auto-promotion back when returning to `uno`.

## Headless Chromium E2E Evidence (`docs/reports/screenshots/`)

17 screenshots captured against the compiled release `host-headless` binary + embedded WASM client (`test-results/e2e-summary.json`, 24 checks, 25 human turns/actions, 0 console/page errors, 0 external requests):

- **CABO baseline (`01`–`08`)**: `01-tv-lobby.png`, `02-phone-host-lobby.png`, `03-tv-lobby-players.png`, `04-phone-hold-peek.png`, `05-phone-active-table.png`, `06-tv-active-game.png`, `07-tv-round-podium.png`, `08-phone-round-summary.png`.
- **Live Zero-Code Visual Pack mod swap (`09`–`10`)**: `09-mod-pack-phone.png`, `10-mod-pack-tv.png` — custom PNG card back & face art (`complete && naturalWidth > 0`), `NEON ARENA MOD` title from `strings.json`, neon palette CSS variables from `theme.json`, bundled preset, WAV SFX serving, restart persistence, reset to built-in, and UI delete.
- **7 Expansion games (`11`–`17`)**: `11-uno-tv.png`, `12-flip7-phone.png`, `13-flip7-vengeance-phone.png`, `14-nope-phone.png`, `15-skyjo-phone.png`, `16-ek-phone.png`, `17-wizard-tv.png`.

### Visual Inspection Fixes Applied Before Final Run
1. Lowered `ModCard` word-label sizing threshold from `> 5` to `> 3` characters in `crates/client-web/src/components.rs` so labels like `Favor` and `Skip` never clip.
2. Updated `.mod-rank-word` in `crates/client-web/style.css` (`0.57rem`, `word-break: normal`, `overflow-wrap: normal`) so `NOMINATE` and `Rainbow Ralphing Cat` avoid mid-word breaks.
3. Added `flex-shrink: 0` on `.turn-pill` and `min-width: 0` on `.mini-game-title` so `YOUR TURN` stays legible at `390px` width.
4. Added `white-space: nowrap; flex-shrink: 0` on `.score-val` and `min-width: 0` on `.score-name` so `0 pts` never wraps onto two lines beside `BOT` badges on TV.
5. Added `.skyjo-slot-btn:disabled { opacity: 1; }` so face-up Skyjo cards stay crisp and vivid.

## Limitations & Manual Smoke Tests
- **Windowed Bevy 3D TV & Solari RT**: Verified headless via `MinimalPlugins` unit tests and `--features solari` compilation; windowed rendering and hardware raytracing on NVIDIA/AMD/Apple Silicon GPUs should be smoke-tested on desktop hardware.
- **GitHub Wiki publication**: GitHub requires a one-time manual "Create the first page" initialization in the repository Wiki UI before `bash scripts/publish-wiki.sh` can push the wiki pages.
