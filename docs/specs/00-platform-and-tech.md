# Spec 00: Platform & Technical Architecture

> Living specification summarizing the shared platform contract across `platform-core`, `server`, `client-web`, `host-headless`, and `host-tv`.

## 1. Core Design Principles

1. **Offline-First & Zero-Install**: Every asset, font stack, SVG icon, QR code, and audio synthesizer is bundled locally or generated procedurally. Guest phones open a URL and play with zero downloads.
2. **Authoritative Server**: Only `crates/server` and the active `GameModule` see hidden deck/hand state. Phones receive strictly projected `PlayerView` payloads and one-shot `PrivateReveal` messages.
3. **Pluggable Game Engine**: Games implement [`GameModule`](../../crates/platform-core/src/game.rs) and declare their own UI-driving `RuleFieldSchema` and `RulePreset`s.
4. **Shared Host Core**: `host-tv` embeds `offline-gaming-server` in-process; `host-headless` runs the same server standalone for CI, Raspberry Pi, or browser-only `/tv` setups.

## 2. Wire Protocol (`platform-core::protocol`)

- **Phone → Server (`ClientMsg`, JSON over `/ws`)**:
  - Lobby/session: `Join`, `UpdateProfile`, `TransferHost`, `KickPlayer`, `AddBot`, `RemoveBot`, `ReplaceWithBot`.
  - Game & rules: `SelectGame`, `UpdateRules`, `ApplyPreset`, `SavePreset`, `DeletePreset`.
  - Flow: `StartGame`, `NextRound`, `ReturnToLobby`, `GameAction { action }`, `Ping`.
- **Server → Phone / `/tv` (`ServerMsg`, JSON over `/ws`)**:
  - `Welcome` (assigned `player_id`, `session_token`, `is_tv`, `host_urls`, `mdns_url`, `qr_svg`, `room`, `game_catalog`, `presets`).
  - `RoomUpdated` (room snapshot + presets).
  - `GameState` (game ID + projected JSON view).
  - `PrivateReveal` (one-shot `{ card_value, owner_id, slot_index, reason }`; **never** persisted inside `GameState`).
  - `EventFeed` (`event_id`, human-readable `summary`, `SfxCue`).
  - `Error { message }` and `Pong`.
- **Server ↔ Bevy `host-tv` (in-process)**:
  - `TvSnapshot` pushed from server to TV UI/3D stage.
  - `HostCommand` issued from mouse/keyboard/gamepad controls on the TV host.

## 3. Schema-Driven Rule Engine (`platform-core::rules`)

Rule fields are defined declaratively with:
- `RuleFieldKind::Int { min, max, step }`
- `RuleFieldKind::Bool`
- `RuleFieldKind::Enum { options }`
- Optional `visible_when` condition for progressive disclosure in lobby UIs.

Validation happens server-side via `validate_rules_against_schema` before applying updates or starting a match. Custom host presets persist locally (ignored in Git via `presets.json` / `data/`).

## 4. PlayLink Studio Avatars (`platform-core::ids`)

Eight consistent avatars (`AVATAR_CATALOG`: Nova, Blaze, Volt, Mint, Orbit, Coral, Frost, Spark) share exact `label`, `glyph`, `color_hex`, and `rgb` values between Bevy 3D totems and phone badges.

## 5. Audio Cues (`SfxCue`)

Shared semantic cue IDs (`Join`, `ButtonTap`, `CardDeal`, `CardFlip`, `CardSwap`, `AbilityTrigger`, `CaboCalled`, `Penalty`, `RoundEnd`, `Victory`, `Kamikaze`) are synthesized procedurally via Web Audio API in `client-web` and optionally native audio (`desktop-audio`) in `host-tv`.

## 6. Hard Offline Web Constraints

Enforced automatically by `scripts/check-contracts.mjs`:
- Zero `http://` / `https://` external URLs (only `http://www.w3.org/2000/svg` and doc comments illustrating LAN addresses).
- Zero `navigator.gpu`, `SharedArrayBuffer`, or `serviceWorker` APIs in `crates/client-web`.
- Single-threaded WASM (`wasm-bindgen = "=0.2.132"`).
