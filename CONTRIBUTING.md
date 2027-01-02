# Contributing

Thanks for checking out **offline-gaming**! This repository is structured for a fast, high-velocity single-developer workflow while keeping strict quality gates via automation.

## Quick Setup

Cross-platform (Windows PowerShell, macOS, and Linux — recommended):

```bash
cargo xtask setup
```

On macOS/Linux with GNU `make`, `make setup` runs `scripts/setup-tools.sh`.

Both ensure the `wasm32-unknown-unknown` target, prebuilt `wasm-bindgen-cli` (`0.2.132`), and `playwright-core` (reusing system Chrome/Edge) are ready. (`scripts/setup-tools.sh` also installs `cargo-deny` `0.22.3` on Linux.)

On Linux, building `host-tv` also requires system dev packages:

```bash
sudo apt-get install -y pkg-config libasound2-dev libudev-dev libxkbcommon-dev libwayland-dev libvulkan-dev
```

## Fast Development Loop

The Cargo workspace `default-members` intentionally excludes `client-web`, `host-tv`, and `xtask` so day-to-day Rust compilation and unit tests stay fast.

| Command (`cargo xtask`, all OSes) | `make` Equivalent | Purpose |
| --------------------------------- | ----------------- | ------- |
| `cargo xtask setup --dev-tools` | `make setup` | Installs `wasm32` target, pinned `wasm-bindgen`, `playwright-core`, plus prebuilt `cargo-nextest`, `trunk`, `bacon`, and `cargo-deny` |
| `cargo xtask doctor` | — | Checks Rust toolchain, dev tools, Node/Playwright, browser binary, cached artifacts, and Vulkan GPU / RT capabilities |
| `cargo xtask precache` | — | Runs `cargo fetch --locked` and precompiles dev, test, `wasm-dev`/`wasm-release`, `host-headless`, and `host-tv` caches sequentially |
| `cargo xtask build-local` | — | Stages a hardware-tailored release bundle under `dist/local-<os>-<arch>/` with starter Visual Pack, launcher scripts, and SHA-256 manifest |
| `cargo xtask test-kit --scope <scope>` | — | Targeted testing kit (`quick`, `game --game <id>`, `web`, `tv`, `full`); keeps `docs/reports/screenshots/` clean unless `--keep-doc-screenshots` is passed |
| `cargo xtask verify-fast` | `make verify-fast` | `contracts` + Dependabot self-test + `cargo fmt --check` + `cargo clippy` + tests (auto-uses `cargo-nextest` if installed) |
| `cargo xtask verify-full` | `make verify-full` | Full verification: `verify-fast`, `build-web --release`, `host-tv` tests/Solari check/clippy, `host-headless` release build, E2E suite, and optional `cargo-deny` |
| `cargo xtask verify-full --gpu --tv-gpu` | — | Same as above, with real GPU Chrome E2E (`E2E_GPU=1`) and native Bevy 3D `host-tv` GPU E2E (`tests/e2e/run-tv-gpu-e2e.mjs`) |
| `cargo xtask build-web --dev` | — | Fast incremental `wasm-dev` build (no LTO, skips gzip budget gate) |
| `cargo xtask dev --watch-packs` | `make dev` | Builds dev WASM bundle, starts `host-headless` with `--watch-packs`, and auto-launches `trunk serve` on `:8081` if `trunk` is installed |
| `cargo xtask dev --tv --watch-packs` | `make run-tv` | Launches Bevy 3D `host-tv` with `desktop-audio,gamepad,dev` (`bevy/dynamic_linking`) and `--watch-packs` (supports `--backend`, `--adapter`, `--graphics`) |
| `cargo xtask e2e --gpu --tv` | `make e2e` | Runs Playwright browser E2E (`--gpu` sets `E2E_GPU=1`) and optional Bevy 3D `host-tv` GPU E2E (`--tv`) |
| `node scripts/check-contracts.mjs` | `make contracts` | Fast <100 ms contract guard (6 checks) |
| `cargo deny check` | `make audit` | Supply-chain advisories, licenses, bans, and sources check |

On Windows PowerShell, `.\scripts\kit.ps1` provides convenient shortcuts for the local dev, bundle, testing kit, and interactive playtest sandbox (`node tests/e2e/playtest-sandbox.mjs`):

```powershell
.\scripts\kit.ps1 doctor
.\scripts\kit.ps1 playtest -Game cabo -Players 2 -Bots 2 -AutoStart
```

**Handy runtime tips:**

- **Visual Pack hot reload:** Run either host with `--watch-packs` (polls `packs_dir` every 1s) or press **`F5`** in `host-tv`. Both browser clients (`?v=<rev>`) and Bevy's `CardMaterialCache` invalidate in-place edits automatically.
- **Fast `host-tv` incremental rebuilds:** Use `--features "desktop-audio,gamepad,dev"` (`bevy/dynamic_linking`). On Windows, never combine `dev` with `--release` or `--features solari` (65,535 DLL export symbol limit).
- **Solari hardware raytracing:** Pass `--features "desktop-audio,gamepad,solari"` and `--graphics solari` at startup (on Windows NVIDIA GPUs, set `WGPU_BACKEND=vulkan`, as DX12 does not expose required RT features in `wgpu 30.0.2`).

## Optional Local Dev Tools (Live Reload & Faster Tests)

These tools are optional and automatically picked up by `cargo xtask` when installed:

| Tool | Config | Purpose |
| ---- | ------ | ------- |
| **`trunk`** | `crates/client-web/Trunk.toml` + `index.trunk.html` | Instant CSS reload and incremental WASM live reload on `http://127.0.0.1:8081` (proxies `/api`, `/packs`, `/ws` to `:8080`). Auto-started by `cargo xtask dev`. |
| **`bacon`** | `bacon.toml` | Background TUI runner with `check`, `clippy`, `test`, `run-headless`, and `run-tv` auto-restart jobs. |
| **`cargo-nextest`** | — | Parallel per-test execution (2–4× faster across the 9 integration/fuzz test binaries). Auto-used by `cargo xtask verify-fast`. |

Install all three via Cargo (or download prebuilt Windows/macOS/Linux archives from each project's GitHub Releases):

```bash
cargo install --locked trunk bacon cargo-nextest
```

> On Windows, `bacon` publishes a prebuilt `x86_64-pc-windows-gnu` zip; `trunk` and `cargo-nextest` publish prebuilt `x86_64-pc-windows-msvc` zips.

## Commit & PR Conventions

Use **Conventional Commits** for commit messages and PR titles (enforced by CI via `scripts/check-conventional-commit.mjs`):

- `feat:` / `feat(game-cabo):` — new feature (minor release bump)
- `fix:` / `fix(server):` — bug fix (patch release bump)
- `perf:` — performance improvement (patch release bump)
- `docs:` — documentation or wiki updates
- `refactor:`, `test:`, `build:`, `ci:`, `chore:`, `style:`, `revert:`
- Add `!` after the type/scope (e.g., `feat(platform-core)!: ...`) for breaking changes.

**Release Please** automatically maintains release PRs, updates `CHANGELOG.md`, bumps workspace versions, and creates tagged GitHub Releases (`vX.Y.Z`). Pushing a `v*` tag builds and checksums Linux, macOS, and Windows binaries for both `host-tv` and `host-headless`.

## Adding a New Game (`GameModule`)

Adding future games (e.g., `game-uno`, `game-skyjo`, `game-flip7`) requires **zero** server rewrite:

1. Create `crates/game-<id>/` depending on `platform-core`.
2. Implement [`GameModule`](crates/platform-core/src/game.rs):
   - `descriptor()` — return `GameDescriptor` with `rule_schema`, `default_rules`, and `built_in_presets`.
   - `validate_rules()` — validate using `validate_rules_against_schema` plus any cross-field rules.
   - `new_match()` — initialize deterministic state from `seed`.
   - `apply_action()` — mutate state atomically and return `Vec<GameEvent>` (`PrivateRevealEvent` for hidden peeks).
   - `start_next_round()` — reset for the next round if `!is_match_over()`.
   - `project_for_player()` — **strictly strip hidden data** for `viewer` (`None` = spectator).
   - `project_for_tv()` — project public stage data only.
   - `is_match_over()` — report whether the match winner is decided.
   - `bot_decide()` — pick a legal action using only information visible to `bot_id`.
3. Register the module in `crates/server`.
4. Add a matching controller view in `crates/client-web` (and optional custom 3D table staging in `crates/host-tv`).
5. Add deterministic unit tests, a multi-hundred-game fuzz test verifying hidden-card invariants, and a headless E2E scenario in `tests/e2e/`.

See [docs/wiki/Architecture-and-Adding-Games.md](docs/wiki/Architecture-and-Adding-Games.md) for the complete walkthrough.

## Architectural & Offline Rules

- Keep the web client 100% self-contained: **zero external URLs, CDNs, or web fonts**.
- Do not use `navigator.gpu`, `SharedArrayBuffer`, or `serviceWorker` in `crates/client-web`.
- Pin every GitHub Action in `.github/workflows/*.yml` to a 40-character commit SHA.
- Run `node scripts/check-contracts.mjs` (or `make contracts`) after editing docs in `docs/wiki/` or adding workflow steps.
