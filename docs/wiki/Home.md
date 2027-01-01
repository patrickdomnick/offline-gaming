# Welcome to the offline-gaming Wiki

**offline-gaming** is a PlayLink-inspired, 100% offline living-room party game platform written in Rust. Run one binary on your TV PC, laptop, or mini-box, scan the QR code from any phone browser — **no app install, no accounts, no internet required**.

First shipped game: **CABO (Official 2nd Edition)** with full Peek/Spy/Swap abilities, Kamikaze, exact `100 → 50` reset, strict memory UX, configurable house rules, custom presets, and smart bots.

## Downloads

Prebuilt, SHA-256 checksummed binaries are published on the [GitHub Releases](https://github.com/patrickdomnick/offline-gaming/releases) page for every tagged version:

- **Linux (`x86_64`)**: `offline-gaming-<ver>-linux-x86_64-tv.tar.gz` and `-headless.tar.gz`
- **macOS (`arm64` / Apple Silicon)**: `offline-gaming-<ver>-macos-arm64-tv.tar.gz` and `-headless.tar.gz`
- **Windows (`x86_64`)**: `offline-gaming-<ver>-windows-x86_64-tv.zip` and `-headless.zip`
- **Checksums**: `SHA256SUMS.txt` (verify with `sha256sum -c SHA256SUMS.txt` or `Get-FileHash`)

> **TV Host vs Headless Host:** Pick **`-tv`** for the Bevy 3D game-show stage with audio, gamepad navigation, and optional Solari raytracing. Pick **`-headless`** for Raspberry Pi / Linux servers or opening `/tv` in any browser.

## Wiki Navigation

- **[Getting Started](Getting-Started.md)** — Run the TV or headless host, join from phones, and fix offline Wi-Fi/hotspot quirks.
- **[CABO Rules & Presets](CABO-Rules-and-Presets.md)** — Official 2nd Edition rules, abilities, Kamikaze, `100 → 50` reset, strict memory UX, and house-rule presets.
- **[Architecture & Adding Games](Architecture-and-Adding-Games.md)** — Crate map, data flow diagram, adding `game-uno` / `game-skyjo` / `game-flip7`, and future native mobile hosts.
- **[Graphics & Raytracing](Graphics-and-Raytracing.md)** — Low/Medium/High PBR tiers, contact shadows, Experimental Bevy Solari path tracing, and GPU compatibility matrix.
- **[Testing & CI](Testing-and-CI.md)** — Fast single-dev loop, contract guards, 500-game fuzz tests, headless Chrome E2E, CodeQL, security scanning, and Release Please.

## Key Links

- [Repository Source](https://github.com/patrickdomnick/offline-gaming)
- [Security Policy](https://github.com/patrickdomnick/offline-gaming/security/policy)
- [Report a Bug or Request a Game](https://github.com/patrickdomnick/offline-gaming/issues)
