# Visual Packs & Modding

**offline-gaming** supports zero-code **Visual Packs** — self-contained folders or `.zip` archives that reskin any (or all) of the 8 built-in games with custom card artwork, backdrops, palettes, typography, localized text, custom sound effects, and bundled rule presets.

All Visual Packs are validated and served strictly from the local host machine — zero internet, zero external CDNs, and zero code compilation required.

---

## 1. Directory Layout & CLI Configuration

Packs live in `packs/<pack-id>/` inside the host's configured packs directory:

- Pass `--packs-dir <path>` to either `host-tv` or `host-headless`.
- Pass `--watch-packs` to automatically poll the packs directory and hot-reload changes on disk (or press **`F5`** in `host-tv`). Pack revisions bump monotonically so both browser clients (`?v=<rev>`) and Bevy 3D `CardMaterialCache` invalidate in-place edits immediately.
- If `--packs-dir` is omitted and `--data-dir <path>` is set, the host defaults to `<data_dir>/packs`.
- If both flags are omitted, the host resolves the OS config directory (`offline-gaming/packs`).

```text
packs/
└── neon-uno/
    ├── pack.json              # Required manifest
    ├── theme.json             # Optional palette, card radius, and font-family overrides
    ├── theme.css              # Optional sanitized stylesheet override
    ├── strings.json           # Optional title, tagline, card label/subtitle & UI overrides
    ├── backdrop.webp          # Optional backdrop.{png,webp,svg,jpg,jpeg}
    ├── font.woff2             # Optional local font (loaded as 'OfflinePackFont')
    ├── cards/                 # Optional card art: <card_key>.{png,webp,svg,jpg,jpeg}
    │   ├── back.png
    │   ├── red_7.webp
    │   └── wild_draw4.svg
    ├── sfx/                   # Optional audio overrides: <cue>.{wav,ogg,mp3}
    │   ├── button_tap.wav
    │   ├── uno_called.ogg
    │   └── victory.mp3
    └── presets/               # Optional read-only bundled RulePreset JSON files
        └── friday-night.json
```

> **Single-root `.zip` support:** When importing a `.zip`, the server automatically unwraps a single top-level folder (for example, `my-pack/pack.json` becomes `pack.json`) and ignores macOS `__MACOSX/` and `.DS_Store` metadata entries.

> **Zero-code fallback:** Every file and field outside `pack.json` is optional. Any omitted card image, SFX cue, backdrop, font, CSS override, theme color, or string seamlessly falls back to the built-in procedural studio art, Web Audio synthesizer, palette, and text. Switching away from a pack (or back to default) clears all CSS custom properties, font `<style>`, and stylesheet `<link>` elements so partial packs never leak stale overrides.

---

## 2. Manifest & Configuration Schemas

### `pack.json` (Required)

| Field | Type | Required | Rules & Default |
| :--- | :--- | :---: | :--- |
| `id` | string | Yes | 2–40 lowercase ASCII chars (`a-z`, `0-9`, `-`, `_`); cannot start with `-` or `_`. |
| `name` | string | Yes | Display name, 1–64 characters (non-empty after trim). |
| `author` | string | No | Defaults to `""`. |
| `version` | string | No | Defaults to `"1.0.0"`. |
| `description` | string | No | Defaults to `""`. |
| `game_id` | string \| null | No | Target game ID (`cabo`, `uno`, `flip7`, `flip7-vengeance`, `nope`, `skyjo`, `exploding-kittens`, `wizard`). Omit, `""`, or `"*"` to make a **universal pack** compatible with every game. Unknown IDs are rejected. |

**Minimal game-scoped example (`pack.json`):**

```json
{
  "id": "midnight-cabo",
  "name": "Midnight CABO",
  "author": "Living Room Studio",
  "version": "1.0.0",
  "description": "High-contrast dark table theme for CABO.",
  "game_id": "cabo"
}
```

**Universal pack example (`pack.json`):**

```json
{
  "id": "velvet-lounge",
  "name": "Velvet Lounge",
  "version": "1.0.0",
  "description": "Warm table felt and custom SFX across every game.",
  "game_id": "*"
}
```

### `theme.json` (Optional)

Controls CSS custom properties on the Leptos web client (`/` phone and `/tv` mirror) as well as felt/spotlight studio tints on the Bevy 3D TV stage (`host-tv`).

| Field | Type | Validation | Web Client CSS Variables |
| :--- | :--- | :--- | :--- |
| `bg_primary` | hex string | `#RGB`, `#RRGGBB`, or `#RRGGBBAA` | `--bg-color`, `--bg-deep` |
| `bg_secondary` | hex string | `#RGB`, `#RRGGBB`, or `#RRGGBBAA` | `--bg-mid` |
| `surface` | hex string | `#RGB`, `#RRGGBB`, or `#RRGGBBAA` | `--surface-color`, `--bg-panel`, `--bg-panel-solid` |
| `accent_primary` | hex string | `#RGB`, `#RRGGBB`, or `#RRGGBBAA` | `--accent-color`, `--cyan` |
| `accent_secondary` | hex string | `#RGB`, `#RRGGBB`, or `#RRGGBBAA` | `--accent-secondary`, `--magenta` |
| `accent_gold` | hex string | `#RGB`, `#RRGGBB`, or `#RRGGBBAA` | `--accent-gold`, `--gold` |
| `text_primary` | hex string | `#RGB`, `#RRGGBB`, or `#RRGGBBAA` | `--text-color`, `--text-main` |
| `text_muted` | hex string | `#RGB`, `#RRGGBB`, or `#RRGGBBAA` | `--muted-color`, `--text-soft`, `--text-dim` |
| `table_felt` | hex string | `#RGB`, `#RRGGBB`, or `#RRGGBBAA` | `--felt-color` |
| `spotlight_tint` | hex string | `#RGB`, `#RRGGBB`, or `#RRGGBBAA` | `--spotlight-tint` |
| `card_radius_px` | `u8` (`0`–`255`) | Integer pixel radius | `--card-radius` |
| `font_family` | string | Disallows `url(`, `;`, `{`, `}` (client also rejects `://`, `\n`, `\r`) | `--font-family`, `--font-display` |

**Example `theme.json`:**

```json
{
  "bg_primary": "#0f172a",
  "bg_secondary": "#1e293b",
  "surface": "#1e293be6",
  "accent_primary": "#38bdf8",
  "accent_secondary": "#f472b6",
  "accent_gold": "#fbbf24",
  "text_primary": "#f8fafc",
  "text_muted": "#94a3b8",
  "table_felt": "#064e3b",
  "spotlight_tint": "#7dd3fc",
  "card_radius_px": 14,
  "font_family": "system-ui, sans-serif"
}
```

### `strings.json` (Optional)

Overrides displayed titles, taglines, card labels/subtitles, and UI strings without touching Rust or HTML.

| Field | Type | Description |
| :--- | :--- | :--- |
| `game_title` | string \| null | Custom title override shown on phone and TV views. |
| `tagline` | string \| null | Custom subtitle/tagline override. |
| `card_labels` | `map<string, string>` | Per-`card_key` label overrides (falls back to built-in label). |
| `card_subtitles` | `map<string, string>` | Per-`card_key` subtitle overrides. |
| `ui_strings` | `map<string, string>` | Key-value UI text override map. |

**Example `strings.json`:**

```json
{
  "game_title": "Midnight CABO",
  "tagline": "Quiet table, sharp memory.",
  "card_labels": {
    "rank_0": "Crown",
    "rank_13": "Shadow 13"
  },
  "card_subtitles": {
    "rank_7": "Check Own",
    "rank_9": "Check Rival"
  },
  "ui_strings": {
    "lobby_badge": "Custom House Deck"
  }
}
```

### Optional Media & Override Files

- **`backdrop.{png,webp,svg,jpg,jpeg}`** — Selected in priority order `png` → `webp` → `svg` → `jpg` → `jpeg`. Served at `/packs/{id}/backdrop.{ext}` and applied to `--backdrop-image` (`data-has-backdrop="true"`).
- **`font.woff2`** — Local WOFF2 webfont served at `/packs/{id}/font.woff2`. Registered via `@font-face` as `'OfflinePackFont'` and prepended to `--font-family` and `--font-display`.
- **`theme.css`** — Optional local stylesheet served at `/packs/{id}/theme.css` and injected as `<link id="pack-theme-css" rel="stylesheet">`. Must pass CSS sanitization (see Section 4).
- **`cards/<card_key>.{png,webp,svg,jpg,jpeg}`** — Files placed directly inside `cards/` override the matching `card_key` on both the web client and the Bevy 3D table renderer.
- **`sfx/<cue>.{wav,ogg,mp3}`** — Files placed directly inside `sfx/` override the matching `SfxCue` audio cue.
- **`presets/*.json`** — Files placed directly inside `presets/` are parsed as `RulePreset` objects and validated against the target game's `rule_schema`. Presets targeting an unknown `game_id` are skipped. Loaded presets are marked read-only (`built_in: true`) with IDs prefixed as `pack-{pack_id}-{slug(preset.id)}` (slug capped at 24 characters, fallback `"preset"`).

**Example `presets/quick-midnight.json`:**

```json
{
  "id": "quick-midnight",
  "game_id": "cabo",
  "name": "Quick Midnight",
  "description": "Fast 60-point CABO match with +15 failed call penalty.",
  "built_in": false,
  "values": {
    "end_mode": { "type": "enum", "value": "score_limit" },
    "target_score": { "type": "int", "value": 60 },
    "fixed_rounds": { "type": "int", "value": 5 },
    "cabo_fail_penalty": { "type": "int", "value": 15 },
    "exact_reset_enabled": { "type": "bool", "value": false },
    "exact_reset_target": { "type": "int", "value": 50 },
    "max_resets_per_game": { "type": "int", "value": 1 },
    "kamikaze_enabled": { "type": "bool", "value": true }
  }
}
```

---

## 3. Host Workflow & HTTP API Routes

In the Lobby, the current **Host** phone displays the Visual Pack Manager where they can:

1. Select an installed compatible pack per game (or reset to the default studio pack).
2. Upload a `.zip` archive directly from the phone or laptop.
3. **Hot-reload** the host's `packs/` directory after copying or editing files on disk.
4. **Delete** an installed pack (active assignments referencing the deleted pack automatically reset).

Pack selection and reload are also exposed over WebSocket (`ClientMsg::SelectVisualPack`, `ClientMsg::ReloadVisualPacks`) and local desktop TV commands (`HostCommand::SelectVisualPack`, `HostCommand::ReloadVisualPacks`).

### HTTP Endpoints

All mutating pack endpoints require the `X-Session-Token` header matching the current room Host's `SessionToken` (non-host or missing tokens receive `403 Forbidden`).

| Method & Route | Auth | Request Body | Success Response | Error Codes |
| :--- | :--- | :--- | :--- | :--- |
| `GET /api/packs` | Public | — | `200 OK` — JSON array of `VisualPackSummary` | — |
| `POST /api/packs/import` | Host (`X-Session-Token`) | Raw `.zip` bytes (max `25 MiB`) | `201 Created` — `VisualPackSummary` | `400` invalid, `403` non-host, `413` too large, `500` I/O |
| `POST /api/packs/reload` | Host (`X-Session-Token`) | — | `200 OK` — JSON array of `VisualPackSummary` | `403` non-host, `500` I/O |
| `DELETE /api/packs/{id}` | Host (`X-Session-Token`) | — | `204 No Content` | `400` invalid ID, `403` non-host, `404` not found, `500` I/O |
| `GET /packs/{id}/{*asset}` | Public | — | `200 OK` — raw asset bytes | `404` not found / blocked / unsafe |

Every asset response from `GET /packs/{id}/{*asset}` sets:

- `Content-Type`: mapped strictly by extension (`json`, `png`, `webp`, `svg`, `jpg`/`jpeg`, `wav`, `ogg`, `mp3`, `woff2`, `css`)
- `Cache-Control: no-cache`
- `X-Content-Type-Options: nosniff`

Importing a pack with the same `id` writes into a sibling `.staging-<uuid>` folder, validates via a full `load_pack_from_dir` pass, and atomically swaps it into place (rolling back from `.backup-<uuid>` on failure).

> **CORS policy:** Cross-origin API access is restricted to local LAN origins (`localhost`, `*.local`, loopback, RFC 1918 private IPs, and IPv4 link-local addresses) with allowed headers `Content-Type` and `X-Session-Token`.

---

## 4. Security Sandboxing & Sanitization Limits

Enforced strictly in `crates/server/src/packs.rs` during both `.zip` import and runtime asset serving:

| Guard | Exact Limit / Rule |
| :--- | :--- |
| Max `.zip` archive size | **`25 MiB`** (`25 * 1024 * 1024` bytes), enforced at both Axum `DefaultBodyLimit` and `PackStore::import_zip` |
| Max total extracted size | **`64 MiB`** (`64 * 1024 * 1024` bytes) across all files in the archive (zip-bomb guard using capped reads) |
| Max file count | **`512`** files per pack (excluding directories, `__MACOSX/`, and `.DS_Store`) |
| ZIP header validation | `archive.validate_header_consistency()` must pass |
| Allowed extensions | `json`, `png`, `webp`, `svg`, `jpg`, `jpeg`, `wav`, `ogg`, `mp3`, `woff2`, `css` (extensionless or unknown extensions rejected) |
| Path traversal & symlinks | Rejects symlinks (`entry.is_symlink()`), null bytes, leading `/` or `\`, parent `..`, root/prefix path components; asset reads canonicalize paths and verify `canon_file.starts_with(&canon_root)` and `is_file()` |
| Pack ID format | 2–40 chars: lowercase ASCII alphanumeric, `-`, or `_`; cannot start with `-` or `_` |
| Hex color validation | `theme.json` color fields must start with `#` and have exactly `3`, `6`, or `8` ASCII hex digits (`#RGB`, `#RRGGBB`, `#RRGGBBAA`) |
| `theme.json` `font_family` | Rejects `url(`, `;`, `{`, `}` (case-insensitive) |
| **SVG sanitization** | Must be valid UTF-8. Rejects (case-insensitive): `<script`, `<foreignobject`, `javascript:`, `vbscript:`, `data:text/html`, `https://`, `@import`, any `http://` URL other than the XML SVG (`http://www.w3.org/2000/svg`) and XLink (`http://www.w3.org/1999/xlink`) namespaces, and any inline event handler token matching `on*=` (such as `onload=`, `onclick=`, `onerror=`) |
| **CSS sanitization** | Must be valid UTF-8. Rejects (case-insensitive): `http://`, `https://`, `@import`, `javascript:`, `expression(`, `data:text/html` |
| Client URL guard | `client-web` only accepts server-relative URLs starting with `/packs/` containing no `..`, `'`, `"`, `(`, `)`, `\n`, or `\r` |
| HTTP serving headers | `Cache-Control: no-cache` and `X-Content-Type-Options: nosniff` on every `/packs/{id}/{*asset}` response |

---

## 5. Audio Cue Overrides (`sfx/<cue>.{wav,ogg,mp3}`)

All **22** canonical `SfxCue::as_key()` keys defined in `crates/platform-core/src/protocol.rs`:

| # | `SfxCue` Variant | Filename Key (`sfx/<key>.*`) | Typical Trigger |
| ---: | :--- | :--- | :--- |
| 1 | `Join` | `join` | Player joins the room or a pack is imported |
| 2 | `ButtonTap` | `button_tap` | General UI/lobby click or minor state transition |
| 3 | `CardDeal` | `card_deal` | Initial deal or drawing cards |
| 4 | `CardFlip` | `card_flip` | Flipping/revealing a card |
| 5 | `CardSwap` | `card_swap` | Exchanging or swapping cards (incl. Juggler pass) |
| 6 | `AbilityTrigger` | `ability_trigger` | Activating a special ability / action card |
| 7 | `CaboCalled` | `cabo_called` | Player calls CABO |
| 8 | `Penalty` | `penalty` | Penalty points, mismatch, Unlucky 7, Zero Lock |
| 9 | `RoundEnd` | `round_end` | Round concludes and scores finalize |
| 10 | `Victory` | `victory` | Match ends and winner podium displays |
| 11 | `Kamikaze` | `kamikaze` | CABO Kamikaze (`[12, 12, 13, 13]`) triggered |
| 12 | `UnoCalled` | `uno_called` | Player calls UNO |
| 13 | `SkipReverse` | `skip_reverse` | Skip or Reverse played |
| 14 | `DrawPenalty` | `draw_penalty` | Forced draw penalty (+2 / +4 / Attack / miss draw) |
| 15 | `Bust` | `bust` | Player busts on a duplicate card (Flip 7 / Vengeance) |
| 16 | `FlipSeven` | `flip_seven` | Player collects 7 distinct numbers |
| 17 | `NopeInterrupt` | `nope_interrupt` | NOPE! / YUP! interrupt played |
| 18 | `Explosion` | `explosion` | Exploding Kitten drawn without Defuse |
| 19 | `Defuse` | `defuse` | Exploding Kitten defused |
| 20 | `TrickWon` | `trick_won` | Trick awarded (Wizard) |
| 21 | `ColumnClear` | `column_clear` | Three matching cards clear a column (Skyjo) |
| 22 | `BidLocked` | `bid_locked` | Player locks or adjusts a bid (Wizard) |

---

## 6. Complete `card_key` Reference (All 8 Games)

Place matching images at `cards/<card_key>.{png,webp,svg,jpg,jpeg}`. Total moddable card slots across the 8 games: **250**.

### `cabo` — CABO (2nd Edition) (`15` keys)

| `card_key` | Label | Category |
| :--- | :--- | :--- |
| `back` | Card Back | Back |
| `rank_0` | 0 (Crown) | Low |
| `rank_1` | 1 | Number |
| `rank_2` | 2 | Number |
| `rank_3` | 3 | Number |
| `rank_4` | 4 | Number |
| `rank_5` | 5 | Number |
| `rank_6` | 6 | Number |
| `rank_7` | 7 (PEEK) | Ability |
| `rank_8` | 8 (PEEK) | Ability |
| `rank_9` | 9 (SPY) | Ability |
| `rank_10` | 10 (SPY) | Ability |
| `rank_11` | 11 (SWAP) | Ability |
| `rank_12` | 12 (SWAP) | Ability |
| `rank_13` | 13 (Risk) | High |

### `uno` — UNO (`55` keys)

| `card_key` | Label | Category |
| :--- | :--- | :--- |
| `back` | Card Back | Back |
| `red_0`, `red_1`, `red_2`, `red_3`, `red_4`, `red_5`, `red_6`, `red_7`, `red_8`, `red_9` | Red 0 – Red 9 | Red |
| `red_skip` | Red Skip | Action |
| `red_reverse` | Red Reverse | Action |
| `red_draw2` | Red Draw 2 | Action |
| `yellow_0`, `yellow_1`, `yellow_2`, `yellow_3`, `yellow_4`, `yellow_5`, `yellow_6`, `yellow_7`, `yellow_8`, `yellow_9` | Yellow 0 – Yellow 9 | Yellow |
| `yellow_skip` | Yellow Skip | Action |
| `yellow_reverse` | Yellow Reverse | Action |
| `yellow_draw2` | Yellow Draw 2 | Action |
| `green_0`, `green_1`, `green_2`, `green_3`, `green_4`, `green_5`, `green_6`, `green_7`, `green_8`, `green_9` | Green 0 – Green 9 | Green |
| `green_skip` | Green Skip | Action |
| `green_reverse` | Green Reverse | Action |
| `green_draw2` | Green Draw 2 | Action |
| `blue_0`, `blue_1`, `blue_2`, `blue_3`, `blue_4`, `blue_5`, `blue_6`, `blue_7`, `blue_8`, `blue_9` | Blue 0 – Blue 9 | Blue |
| `blue_skip` | Blue Skip | Action |
| `blue_reverse` | Blue Reverse | Action |
| `blue_draw2` | Blue Draw 2 | Action |
| `wild` | Wild | Wild |
| `wild_draw4` | Wild Draw 4 | Wild |

### `flip7` — Flip 7 (`23` keys)

| `card_key` | Label | Category |
| :--- | :--- | :--- |
| `back` | Card Back | Back |
| `num_0` | 0 | Number |
| `num_1` | 1 | Number |
| `num_2` | 2 | Number |
| `num_3` | 3 | Number |
| `num_4` | 4 | Number |
| `num_5` | 5 | Number |
| `num_6` | 6 | Number |
| `num_7` | 7 | Number |
| `num_8` | 8 | Number |
| `num_9` | 9 | Number |
| `num_10` | 10 | Number |
| `num_11` | 11 | Number |
| `num_12` | 12 | Number |
| `mod_plus2` | +2 | Modifier |
| `mod_plus4` | +4 | Modifier |
| `mod_plus6` | +6 | Modifier |
| `mod_plus8` | +8 | Modifier |
| `mod_plus10` | +10 | Modifier |
| `mod_x2` | x2 | Modifier |
| `act_freeze` | Freeze | Action |
| `act_flip_three` | Flip Three | Action |
| `act_second_chance` | Second Chance | Action |

### `flip7-vengeance` — Flip 7: With a Vengeance (`28` keys)

| `card_key` | Label | Category |
| :--- | :--- | :--- |
| `back` | Card Back | Back |
| `num_1`, `num_2`, `num_3`, `num_4`, `num_5`, `num_6`, `num_7`, `num_8`, `num_9`, `num_10`, `num_11`, `num_12`, `num_13` | 1 – 13 | Number |
| `special_zero` | 0 (The Zero) | Special |
| `unlucky_7` | Unlucky 7 | Special |
| `lucky_13` | Lucky 13 | Special |
| `mod_minus2` | -2 | Modifier |
| `mod_minus4` | -4 | Modifier |
| `mod_minus6` | -6 | Modifier |
| `mod_minus8` | -8 | Modifier |
| `mod_minus10` | -10 | Modifier |
| `mod_div2` | ÷2 | Modifier |
| `act_just_one_more` | Just One More | Action |
| `act_flip_four` | Flip Four | Action |
| `act_swap` | Swap | Action |
| `act_steal` | Steal | Action |
| `act_discard` | Discard | Action |

### `nope` — NOPE! (`37` keys)

| `card_key` | Label | Category |
| :--- | :--- | :--- |
| `back` | Card Back | Back |
| `c_red_1`, `c_red_2`, `c_red_3` | RED 1, RED 2, RED 3 | Single |
| `c_blue_1`, `c_blue_2`, `c_blue_3` | BLUE 1, BLUE 2, BLUE 3 | Single |
| `c_yellow_1`, `c_yellow_2`, `c_yellow_3` | YELLOW 1, YELLOW 2, YELLOW 3 | Single |
| `c_green_1`, `c_green_2`, `c_green_3` | GREEN 1, GREEN 2, GREEN 3 | Single |
| `d_red_blue_1`, `d_red_blue_2`, `d_red_blue_3` | RED / BLUE 1–3 | Dual |
| `d_red_yellow_1`, `d_red_yellow_2`, `d_red_yellow_3` | RED / YELLOW 1–3 | Dual |
| `d_red_green_1`, `d_red_green_2`, `d_red_green_3` | RED / GREEN 1–3 | Dual |
| `d_blue_yellow_1`, `d_blue_yellow_2`, `d_blue_yellow_3` | BLUE / YELLOW 1–3 | Dual |
| `d_blue_green_1`, `d_blue_green_2`, `d_blue_green_3` | BLUE / GREEN 1–3 | Dual |
| `d_yellow_green_1`, `d_yellow_green_2`, `d_yellow_green_3` | YELLOW / GREEN 1–3 | Dual |
| `act_reset` | RESET | Action |
| `act_invisible_red` | INVISIBLE RED | Action |
| `act_invisible_blue` | INVISIBLE BLUE | Action |
| `act_invisible_yellow` | INVISIBLE YELLOW | Action |
| `act_invisible_green` | INVISIBLE GREEN | Action |
| `act_nominate` | NOMINATE | Action |

### `skyjo` — Skyjo (`16` keys)

| `card_key` | Label | Category |
| :--- | :--- | :--- |
| `back` | Card Back | Back |
| `skyjo_neg2` | -2 | Negative |
| `skyjo_neg1` | -1 | Negative |
| `skyjo_0` | 0 | Zero |
| `skyjo_1` | 1 | Low |
| `skyjo_2` | 2 | Low |
| `skyjo_3` | 3 | Low |
| `skyjo_4` | 4 | Low |
| `skyjo_5` | 5 | Medium |
| `skyjo_6` | 6 | Medium |
| `skyjo_7` | 7 | Medium |
| `skyjo_8` | 8 | Medium |
| `skyjo_9` | 9 | High |
| `skyjo_10` | 10 | High |
| `skyjo_11` | 11 | High |
| `skyjo_12` | 12 | High |

### `exploding-kittens` — Exploding Kittens (`14` keys)

| `card_key` | Label | Category |
| :--- | :--- | :--- |
| `back` | Card Back | Back |
| `defuse` | Defuse | Defense |
| `nope` | Nope | Interrupt |
| `attack` | Attack | Action |
| `skip` | Skip | Action |
| `favor` | Favor | Action |
| `shuffle` | Shuffle | Action |
| `see_future` | See the Future | Action |
| `cat_taco` | Tacocat | Cat |
| `cat_melon` | Cattermelon | Cat |
| `cat_potato` | Hairy Potato Cat | Cat |
| `cat_beard` | Beard Cat | Cat |
| `cat_rainbow` | Rainbow Ralphing Cat | Cat |
| `exploding_kitten` | Exploding Kitten | Hazard |

### `wizard` — Wizard (`62` keys)

| `card_key` | Label | Category |
| :--- | :--- | :--- |
| `back` | Card Back | Back |
| `red_1`, `red_2`, `red_3`, `red_4`, `red_5`, `red_6`, `red_7`, `red_8`, `red_9`, `red_10`, `red_11`, `red_12`, `red_13` | Red 1 – Red 13 | Red |
| `yellow_1`, `yellow_2`, `yellow_3`, `yellow_4`, `yellow_5`, `yellow_6`, `yellow_7`, `yellow_8`, `yellow_9`, `yellow_10`, `yellow_11`, `yellow_12`, `yellow_13` | Yellow 1 – Yellow 13 | Yellow |
| `green_1`, `green_2`, `green_3`, `green_4`, `green_5`, `green_6`, `green_7`, `green_8`, `green_9`, `green_10`, `green_11`, `green_12`, `green_13` | Green 1 – Green 13 | Green |
| `blue_1`, `blue_2`, `blue_3`, `blue_4`, `blue_5`, `blue_6`, `blue_7`, `blue_8`, `blue_9`, `blue_10`, `blue_11`, `blue_12`, `blue_13` | Blue 1 – Blue 13 | Blue |
| `wizard` | Wizard | Base Special |
| `jester` | Jester | Base Special |
| `dragon` | Dragon | Anniversary |
| `fairy` | Fairy | Anniversary |
| `bomb` | Bomb | Anniversary |
| `werewolf` | Werewolf | Anniversary |
| `juggler` | Juggler (7.5) | Anniversary |
| `cloud` | Cloud (9.75) | Anniversary |
| `shapeshifter` | Shapeshifter | Anniversary |
