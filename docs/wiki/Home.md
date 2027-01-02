# Welcome to the offline-gaming Wiki

**offline-gaming** is a PlayLink-inspired, 100% offline living-room party game platform written in Rust. Run one binary on your TV PC, laptop, or mini-box, scan the QR code from any phone browser — **no app install, no accounts, no internet required**.

Ships with **8 complete party card games** (up to **8 seated players**, plus Spectators and AI bots), a **data-driven Bevy 3D Table Renderer** (`TableSceneSpec`), and **zero-code Visual Packs** for custom cards, backdrops, palettes, fonts, SFX, strings, and bundled presets.

## Dedicated Game Pages

- **[CABO (2nd Edition)](Game-CABO.md)** (`cabo`, 2–4p) — strict-memory bluffing, Peek/Spy/Swap, Kamikaze, `100 → 50` reset
- **[UNO](Game-UNO.md)** (`uno`, 2–8p) — stacking `+2`/`+4`, draw-until-playable, `7–0` swaps, Jump-In
- **[Flip 7](Game-Flip-7.md)** (`flip7`, 2–8p) — push-your-luck modifiers, Freeze, Flip Three, Second Chance
- **[Flip 7: With a Vengeance](Game-Flip-7-With-a-Vengeance.md)** (`flip7-vengeance`, 2–8p) — Zero Lock, Unlucky 7, Lucky 13, Brutal Mode
- **[NOPE!](Game-NOPE.md)** (`nope`, 2–6p) — reverse-shedding knockout, Reset, Invisible, Nominate
- **[Skyjo](Game-Skyjo.md)** (`skyjo`, 2–8p) — `3×4` grid, column clears, double opener penalty
- **[Exploding Kittens](Game-Exploding-Kittens.md)** (`exploding-kittens`, 2–8p) — Base / Party Pack auto-scaling, untimed Pass/Nope window
- **[Wizard](Game-Wizard.md)** (`wizard`, 3–6p) — hidden bidding, Screw the Dealer, 7 AMIGO Anniversary specials

## Downloads (Ready-to-Run Executables)

Open the **[Latest Release](https://github.com/patrickdomnick/offline-gaming/releases/latest)**, expand **Assets**, and download the archive for your OS:

- **Windows (`x86_64`)**: `offline-gaming-<ver>-windows-x86_64-tv.zip` *(3D TV Host)* or `-headless.zip` *(CLI)* — extract and run `host-tv.exe` or `host-headless.exe`
- **macOS (`arm64` / Apple Silicon)**: `offline-gaming-<ver>-macos-arm64-tv.tar.gz` or `-headless.tar.gz`
- **Linux (`x86_64`)**: `offline-gaming-<ver>-linux-x86_64-tv.tar.gz` or `-headless.tar.gz`
- **Checksums**: `SHA256SUMS.txt` (verify with `sha256sum -c SHA256SUMS.txt` or `Get-FileHash`)

> **TV Host vs Headless Host:** Pick **`-tv`** for the Bevy 3D game-show stage (`TableSceneSpec`) with audio, gamepad navigation, and optional Solari raytracing (Vulkan on Windows NVIDIA). Pick **`-headless`** for Raspberry Pi / Linux servers or opening `/tv` in any browser. Both binaries support `--packs-dir` and `--watch-packs` for zero-code Visual Packs.

## Platform Guides

- **[Getting Started](Getting-Started.md)** — Run the TV or headless host (`--packs-dir`, `--watch-packs`), join from phones, and fix offline Wi-Fi/hotspot quirks.
- **[Game Catalog & Rules](Game-Catalog-and-Rules.md)** — Side-by-side overview of all 8 games, room capacity & spectator auto-balancing.
- **[CABO Quick Sheet](CABO-Rules-and-Presets.md)** — Compact standalone rule sheet for CABO (2nd Edition).
- **[Visual Packs & Modding](Visual-Packs-and-Modding.md)** — Folder/ZIP layout, manifest & theme schemas, live reload (`--watch-packs`, `F5`), sandboxing limits, HTTP API, all 22 `SfxCue`s, and complete `card_key` tables for all 8 games.
- **[Architecture & Adding Games](Architecture-and-Adding-Games.md)** — Crate map, data flow diagram, `TableSceneSpec` 3D projection, Visual Packs, adding new games, and future native mobile hosts.
- **[Graphics & Raytracing](Graphics-and-Raytracing.md)** — Low/Medium/High PBR tiers, contact shadows, Experimental Bevy Solari path tracing (Vulkan requirement on Windows), and GPU compatibility matrix.
- **[Testing & CI](Testing-and-CI.md)** — Cross-platform `cargo xtask` workflow, `trunk`/`bacon`/`cargo-nextest`, 6 contract guards, fuzz tests, GPU E2E (`E2E_GPU=1`, `run-tv-gpu-e2e.mjs`), CodeQL, security scanning, and Release Please.

## Key Links

- [Repository Source](https://github.com/patrickdomnick/offline-gaming)
- [All Releases](https://github.com/patrickdomnick/offline-gaming/releases)
- [Security Policy](https://github.com/patrickdomnick/offline-gaming/security/policy)
- [Report a Bug or Request a Game](https://github.com/patrickdomnick/offline-gaming/issues)
