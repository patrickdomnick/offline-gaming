# Security Policy

## Supported Versions

Only the latest release on `main` (and the most recent tagged `v*` release) receives security fixes.

| Version | Supported |
| ------- | --------- |
| `0.1.x` | Yes       |

## Threat Model: Offline LAN Party Hosting

**offline-gaming** is intentionally built for trusted, offline local networks (living-room Wi-Fi, travel routers, or phone hotspots without internet access).

### Plain HTTP on LAN (Intentional Trade-Off)

- Phone browsers connect over plain `http://<lan-ip>:<port>` and `ws://<lan-ip>:<port>/ws`.
- Generating valid browser-trusted TLS certificates without internet access or manual root-CA installation on every guest's phone is impractical for walk-up party play.
- **Do not expose `host-headless` or `host-tv` directly to the public internet or untrusted public Wi-Fi.** Put it behind a trusted LAN, personal hotspot, or reverse proxy with TLS if you ever intentionally host beyond your living room.

### Strict Server-Side Hidden-Card Projection

Game fairness and cheat resistance are enforced by the authoritative server in `crates/server`:

- All deck state, opponent hands, and face-down values stay exclusively on the host.
- Every `GameModule` implementation (`crates/platform-core/src/game.rs`) must strip hidden information in `project_for_player` and `project_for_tv`.
- One-shot peeks/spies are transmitted strictly to the acting player via `ServerMsg::PrivateReveal` and are never stored in broadcast `GameState` snapshots or TV views.
- Session tokens (`SessionToken`) are opaque values used solely for LAN seat reconnection via browser `localStorage`.

### Zero External Network Dependencies

- The embedded Leptos WASM web client loads zero external CDNs, fonts, analytics, or third-party scripts (`scripts/check-contracts.mjs` enforces this on every commit and PR).
- No `SharedArrayBuffer`, COOP/COEP headers, `serviceWorker`, or WebGPU APIs are required on guest phones.

## Automated Supply-Chain Controls

- **CodeQL** static analysis across Rust, JavaScript/TypeScript, and GitHub Actions (weekly + push/PR).
- **Dependabot** weekly updates with a 7-day cooldown and automated auto-merge gating for minor/patch/security updates.
- **`cargo-deny`** checks advisories, licenses (permissive allow-list, copyleft denied), bans, and crate sources.
- **`cargo-audit`** checks `Cargo.lock` against the RustSec advisory database.
- **Pinned GitHub Actions** — every `uses:` entry is locked to an immutable 40-character commit SHA.
- **Release Checksums** — every tagged binary release publishes a unified `SHA256SUMS.txt` so users can verify downloaded archives.

## Reporting a Vulnerability

Please report security vulnerabilities privately using **GitHub Security Advisories** (the **Security -> Report a vulnerability** button on this repository) instead of opening a public issue.

Include:
1. A concise description of the issue and potential impact (for example, hidden-card leak, server crash/DoS, arbitrary file read, or XSS in lobby names).
2. Steps to reproduce or a minimal proof-of-concept.
3. The affected version, OS, and host binary (`host-tv` or `host-headless`).

You can expect an initial acknowledgement within a few days and coordinated disclosure once a fix is released.
