# Spec 02: Verification & Playtest Matrix

> Living specification defining automated gates and manual living-room playtest checklists.

## 1. Automated Verification Gates

| Layer | Command / Job | What It Proves |
| ----- | ------------- | -------------- |
| Contract Guards | `make contracts` (`contracts-and-lint`) | Zero external URLs/CDNs, no `navigator.gpu`/`SharedArrayBuffer`/`serviceWorker`, 100% SHA-pinned workflows, Release Please manifest matches `Cargo.toml`, valid wiki sidebar links. |
| Format & Lint | `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` | Clean formatting and warning-free compilation across all 6 workspace crates. |
| Core & Fuzz | `cargo test` (`core-and-server-tests`) | Deterministic unit tests for `platform-core`, `game-cabo`, and `offline-gaming-server`, including multi-hundred-game CABO fuzz sweeps checking scoring, Kamikaze, exact `100 → 50` reset, phase integrity, and zero hidden-card leakage. |
| WASM & Headless E2E | `make e2e` (`wasm-and-e2e`) | Real `wasm-release` build via `scripts/build-web.sh`, real `host-headless` server, and Playwright Chromium driving multiple phone contexts + `/tv` mirror through lobby join, rule preset editing, initial peeks, turns, abilities, CABO call, round end, and reconnection. Screenshots archived as CI artifacts. |
| TV Host ECS & Features | `host-tv-desktop-check` | Headless Bevy `MinimalPlugins` tests plus `cargo check -p host-tv --features "desktop-audio,gamepad,solari"`. |
| Supply Chain & SAST | `security.yml` + `codeql.yml` | `cargo-deny` (advisories, permissive licenses, bans, sources), `cargo-audit` (RustSec), and CodeQL across Rust, JS/TS, and Actions. |

## 2. Manual Living-Room Playtest Checklist (Pre-Release)

Run before cutting a major release or shipping major visual/network changes:

1. **Offline Phone Join**
   - Disable internet on a Wi-Fi router or enable a phone personal hotspot (no cellular uplink).
   - Start `host-tv` on laptop/PC connected to a TV via HDMI.
   - Scan QR code from at least **1 iOS Safari** and **1 Android Chrome** device.
   - Confirm sub-2-second join, crisp avatar badge rendering, and zero console/network errors.
2. **Reconnection Stress**
   - Lock a phone mid-turn for 15 seconds, unlock, and confirm automatic WebSocket reconnect back into the exact seat without revealing forgotten face-down cards.
   - Refresh the browser tab and confirm `SessionToken` restores the seat seamlessly.
3. **Full CABO Match Playfeel**
   - Verify Peek (`7/8`), Spy (`9/10`), and Swap (`11/12`) feel unambiguous with clear target highlighting and one-shot reveal dismiss.
   - Verify audio cues fire on both phones (after first gesture) and TV (`desktop-audio`), with mute controls working.
4. **Graphics Presets & Hardware Compatibility**
   - Test **Low**, **Medium**, and **High** PBR presets on integrated laptop graphics (stable frame pacing, readable cards from couch distance).
   - On RTX/DX12/Vulkan RT-capable GPUs, test **Experimental Solari** raytracing mode and verify graceful fallback if unsupported.
5. **Controller / Keyboard TV Navigation**
   - Navigate lobby Start Game, Add Bot, Preset selection, and Graphics tier using keyboard and gamepad (`gamepad` feature).
