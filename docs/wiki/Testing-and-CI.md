# Testing & CI

**offline-gaming** is engineered for high single-developer velocity: fast local feedback for everyday work, paired with thorough GPU-free CI and supply-chain automation on GitHub.

## 1. Fast Local Development Loop

```bash
# Daily fast loop (<10 seconds incremental):
make verify-fast
# Runs: contracts + cargo fmt --check + cargo clippy (default members) + cargo test (default members)

# Full pre-release / PR loop:
make verify-full
# Adds: workspace clippy, cargo-deny/audit, WASM build, release host-headless,
# Playwright Chromium E2E, host-tv MinimalPlugins tests, and Solari feature check.
```

Individual targets:

- `make contracts` — Runs `node scripts/check-contracts.mjs` (<100 ms, **6 checks**):
  1. `offline-urls` — Zero external URLs/CDNs in `crates/client-web` and `crates/server/web-dist/index.html`
  2. `client-web-apis` — No `navigator.gpu`, `SharedArrayBuffer`, or `serviceWorker` in `crates/client-web`
  3. `workflow-sha-pinning` — Every `uses:` in `.github/workflows/*.yml` pinned to a 40-char commit SHA
  4. `release-please-sync` — `release-please-config.json` & `.release-please-manifest.json` valid and synced to `Cargo.toml`
  5. `wiki-sidebar-links` — Every page linked in `docs/wiki/_Sidebar.md` exists
  6. `game-catalog-and-mod-docs` — All 8 game crates (`game-cabo`, `game-uno`, `game-flip7`, `game-flip7-vengeance`, `game-nope`, `game-skyjo`, `game-exploding-kittens`, `game-wizard`) appear in root `Cargo.toml` workspace `members` and exist under `crates/<crate>/Cargo.toml`, and `docs/wiki/Visual-Packs-and-Modding.md` exists and documents all 8 game IDs
- `make e2e` — Builds the real `wasm-release` Leptos bundle and release `host-headless`, then runs `node tests/e2e/run-e2e.mjs` reusing system Chrome.
- `make audit` — Runs `cargo deny check` (advisories, licenses, bans, sources) and `cargo audit` (if installed locally).

## 2. GitHub Actions Pipeline

All workflows live in `.github/workflows/`, enforce least-privilege `permissions`, use concurrency cancellation, and pin **100%** of third-party actions to immutable 40-character commit SHAs.

| Workflow | Purpose |
| -------- | ------- |
| `ci.yml` (`CI (Pull Request Gate)`) | 4 parallel jobs: `contracts-and-lint` (PR Conventional Commit check, contracts, Dependabot classifier self-test, `rustfmt`, workspace `clippy`), `core-and-server-tests` (default members: `platform-core`, all 8 game crates + fuzz suites, `server` incl. pack sandboxing tests, `host-headless`), `wasm-and-e2e` (WASM + headless Chrome E2E + screenshot artifacts), and `host-tv-desktop-check` (headless Bevy ECS tests + `desktop-audio,gamepad,solari` check). |
| `codeql.yml` | Weekly + push/PR static analysis across `rust`, `javascript-typescript`, and `actions`. |
| `security.yml` | `embarkstudios/cargo-deny-action` (advisories, permissive licenses, bans, sources) and `rustsec/audit-check` (RustSec). |
| `dependabot-auto-merge.yml` | Runs after `CI (Pull Request Gate)` completes cleanly; uses `scripts/classify-dependabot-pr.mjs` to auto-approve & squash-merge non-major minor/patch/security updates while holding major bumps and pinned `wasm-bindgen` bumps. |
| `release.yml` | **Release Please** maintains version bump PRs, `CHANGELOG.md`, and tagged GitHub Releases from Conventional Commits. |
| `release-binaries.yml` | Triggered on `v*` tag push (or manual `workflow_dispatch`): builds embedded-WASM `host-headless` and `host-tv` (with `desktop-audio,gamepad,solari`) on Linux (`x86_64`), macOS (`arm64`), and Windows (`x86_64`), generates a unified `SHA256SUMS.txt`, and attaches everything to the GitHub Release. |

> **Release Please tag note:** GitHub's default `GITHUB_TOKEN` intentionally prevents tags it creates from triggering downstream `push: tags` workflows. Configure an optional `RELEASE_PLEASE_TOKEN` repository secret if you want automatic binary builds immediately when merging Release Please PRs, or trigger **Release Binaries** manually via `workflow_dispatch` with the `release_tag` input.

## 3. Syncing the GitHub Wiki

The source of truth for all wiki pages lives in `docs/wiki/`. Once the GitHub Wiki is initialized once on GitHub.com (create any placeholder first page), sync changes anytime with:

```bash
bash scripts/publish-wiki.sh
```
