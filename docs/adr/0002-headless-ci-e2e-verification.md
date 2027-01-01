# ADR 0002: Headless CI & E2E Verification Without a GPU

- **Status:** Accepted
- **Date:** 2027-01-01

## Context

Desktop 3D games frequently skip automated testing in CI because GitHub-hosted runners lack hardware GPUs, Vulkan drivers, or physical audio devices. Skipping verification allows rule regressions, hidden-card leaks, WebSocket protocol mismatches, and phone-browser UX breaks to reach living-room game nights.

## Decision

Split runtime verification into four fast, deterministic layers that all run cleanly on CPU-only Linux CI runners:

1. **Sub-second contract guards (`scripts/check-contracts.mjs`)**: Enforce zero external URLs/CDNs, forbidden web APIs, SHA-pinned GitHub Actions, Release Please manifest sync, and valid wiki sidebar links on every PR.
2. **Pure Rust rule & fuzz tests (`cargo test` on default members)**: Deterministic seeded match simulations (including 500-game CABO fuzz sweeps) asserting legal phase transitions, scoring edge cases (e.g., exact `100 → 50` reset, Kamikaze), and strict zero-leak projection invariants.
3. **Real browser E2E against `host-headless` (`tests/e2e/run-e2e.mjs`)**: Compile the real `wasm-release` Leptos bundle, start the real `host-headless` binary, and drive multi-phone + `/tv` browser mirror sessions in headless Chromium via `playwright-core` (reusing system Chrome). Capture screenshots as CI artifacts for visual inspection.
4. **Headless Bevy ECS tests & feature compilation (`host-tv`)**: Test TV state sync and staging logic with Bevy `MinimalPlugins` (no GPU/window required), plus `cargo check -p host-tv --features "desktop-audio,gamepad,solari"` to keep optional desktop/raytracing code compiling cleanly on every PR.

## Consequences

### Positive
- Every PR verifies the entire stack from rule engine to compiled WASM phone UI to Bevy ECS and Solari feature flags without self-hosted GPU runners.
- Fast default feedback: `core-and-server-tests` and `contracts-and-lint` finish well ahead of heavy Bevy compilation.
- Screenshot artifacts from headless Chromium catch layout, contrast, QR rendering, and responsive mobile bugs automatically.

### Trade-offs
- Visual pixel parity of Bevy 3D PBR and hardware Solari raytracing still benefits from periodic manual playtests on desktop GPUs (tracked in `docs/specs/02-verification-and-playtest.md`).
