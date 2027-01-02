# Welcome to the offline-gaming Wiki

**offline-gaming** is a PlayLink-inspired, 100% offline living-room party game platform written in Rust. Run one binary on your TV PC, laptop, or mini-box, scan the QR code from any phone browser — **no app install, no accounts, no internet required**.

Ships with **8 complete party card games** (up to **8 seated players**, plus Spectators and AI bots), a **data-driven Bevy 3D Table Renderer** (`TableSceneSpec`), and **zero-code Visual Packs** for custom cards, backdrops, palettes, fonts, SFX, strings, and bundled presets:

- **CABO (2nd Edition)** (`cabo`, 2–4p) · **UNO** (`uno`, 2–8p) · **Flip 7** (`flip7`, 2–8p) · **Flip 7: With a Vengeance** (`flip7-vengeance`, 2–8p)
- **NOPE!** (`nope`, 2–6p) · **Skyjo** (`skyjo`, 2–8p) · **Exploding Kittens** (`exploding-kittens`, 2–8p) · **Wizard** (`wizard`, 3–6p)

## Downloads

Prebuilt, SHA-256 checksummed binaries are published on the [GitHub Releases](https://github.com/patrickdomnick/offline-gaming/releases) page for every tagged version:

- **Linux (`x86_64`)**: `offline-gaming-<ver>-linux-x86_64-tv.tar.gz` and `-headless.tar.gz`
- **macOS (`arm64` / Apple Silicon)**: `offline-gaming-<ver>-macos-arm64-tv.tar.gz` and `-headless.tar.gz`
- **Windows (`x86_64`)**: `offline-gaming-<ver>-windows-x86_64-tv.zip` and `-headless.zip`
- **Checksums**: `SHA256SUMS.txt` (verify with `sha256sum -c SHA256SUMS.txt` or `Get-FileHash`)

> **TV Host vs Headless Host:** Pick **`-tv`** for the Bevy 3D game-show stage (`TableSceneSpec`) with audio, gamepad navigation, and optional Solari raytracing. Pick **`-headless`** for Raspberry Pi / Linux servers or opening `/tv` in any browser. Both binaries support `--packs-dir` for zero-code Visual Packs.

## Wiki Navigation

- **[Getting Started](Getting-Started.md)** — Run the TV or headless host (`--packs-dir`), join from phones, and fix offline Wi-Fi/hotspot quirks.
- **[Game Catalog & Rules](Game-Catalog-and-Rules.md)** — All 8 games, `GAME_ID`s, player caps, deck compositions, configurable rules, presets, and special mechanics.
- **[CABO Rules & Presets](CABO-Rules-and-Presets.md)** — Quick-reference sheet for CABO (2nd Edition), Kamikaze, `100 → 50` reset, and strict memory UX.
- **[Visual Packs & Modding](Visual-Packs-and-Modding.md)** — Folder/ZIP layout, manifest & theme schemas, sandboxing limits, HTTP API, all 22 `SfxCue`s, and complete `card_key` tables for all 8 games.
- **[Architecture & Adding Games](Architecture-and-Adding-Games.md)** — Crate map, data flow diagram, `TableSceneSpec` 3D projection, Visual Packs, adding new games, and future native mobile hosts.
- **[Graphics & Raytracing](Graphics-and-Raytracing.md)** — Low/Medium/High PBR tiers, contact shadows, Experimental Bevy Solari path tracing, and GPU compatibility matrix.
- **[Testing & CI](Testing-and-CI.md)** — Fast single-dev loop, 6 contract guards, fuzz tests, headless Chrome E2E, CodeQL, security scanning, and Release Please.

## Key Links

- [Repository Source](https://github.com/patrickdomnick/offline-gaming)
- [Security Policy](https://github.com/patrickdomnick/offline-gaming/security/policy)
- [Report a Bug or Request a Game](https://github.com/patrickdomnick/offline-gaming/issues)
