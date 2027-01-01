# Contributing

Thanks for checking out **offline-gaming**! This repository is structured for a fast, high-velocity single-developer workflow while keeping strict quality gates via automation.

## Quick Setup

```bash
make setup
```

`make setup` runs `scripts/setup-tools.sh`, ensuring the `wasm32-unknown-unknown` target, prebuilt `wasm-bindgen-cli` (`0.2.132`), `cargo-deny` (`0.22.3`), and `playwright-core` (reusing system Chrome) are ready.

On Linux, building `host-tv` also requires system dev packages:

```bash
sudo apt-get install -y pkg-config libasound2-dev libudev-dev libxkbcommon-dev libwayland-dev libvulkan-dev
```

## Fast Development Loop

The Cargo workspace `default-members` intentionally excludes `client-web` and `host-tv` so day-to-day Rust compilation and unit tests stay sub-second to few-second fast.

| Command | Purpose |
| ------- | ------- |
| `make verify-fast` | `contracts` + `cargo fmt --check` + `cargo clippy` (default members) + `cargo test` (default members) |
| `make verify-full` | Full workspace clippy, `build-web`, `host-headless` release build, `e2e` headless Chrome playtest, `host-tv` tests & desktop feature check, and `audit` |
| `make dev` | Builds WASM bundle and starts `host-headless` for fast browser testing |
| `make run-tv` | Builds WASM bundle and launches the Bevy 3D TV host |
| `make run-tv-solari` | Launches `host-tv` with experimental Bevy Solari raytracing/path-tracing enabled |
| `make contracts` | Runs `node scripts/check-contracts.mjs` (<100 ms guard) |
| `make audit` | Runs `cargo deny check` and (if installed) `cargo audit` |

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
- Run `make contracts` after editing docs in `docs/wiki/` or adding workflow steps.
