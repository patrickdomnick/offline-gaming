> [Home](Home.md) · [Game Catalog & Rules](Game-Catalog-and-Rules.md) · [Visual Packs & Modding](Visual-Packs-and-Modding.md)

# Skyjo

*Flip, swap, clear matching columns, and chase the lowest score.*

| Property | Value |
| :--- | :--- |
| **`GAME_ID`** | `skyjo` |
| **Players** | `2–8` |
| **Deck Size** | `150` cards (`-2`×5, `-1`×10, `0`×15, `1–12`×10 each) |
| **Crate** | [`crates/game-skyjo`](../../crates/game-skyjo) |
| **Built-In Presets** | `4` (`official-skyjo`, `quick-skyjo`, `three-round-skyjo`, `no-doubles`) |
| **Moddable `card_key`s** | `16` (see [Visual Packs & Modding](Visual-Packs-and-Modding.md)) |

---

## Screenshots

| TV Stage (`/tv`) | Phone Controller |
| :---: | :---: |
| ![Skyjo TV Stage](../reports/screenshots/15-skyjo-tv.png) | ![Skyjo Phone Controller](../reports/screenshots/15-skyjo-phone.png) |

---

## Goal & 3×4 Grid Flow

Finish with the **lowest total score** when someone reaches `target_score` (default `100`). Every player manages a **12-card (`3 rows × 4 cols`)** grid starting face-down.

1. Reveal 2 cards initially; highest visible sum starts the round.
2. On your turn:
   - **Draw from Deck:** swap into any grid slot, **or** discard it and flip a face-down slot.
   - **Take Top Discard:** must swap into a grid slot (old card goes to discard).

---

## Special Mechanics

- **Column Clear (`column_clear_enabled`):** Three matching face-up cards in the same vertical column are discarded immediately (worth **`0`**).
- **Double Opener Penalty (`double_opener_penalty`):** The first player to flip all remaining cards triggers one final turn for everyone else. If the opener does not have the strictly lowest positive round score, their round score is **doubled**.

---

## Configurable Rule Knobs

| Key | Type / Range | Default | Description |
| :--- | :--- | :---: | :--- |
| `end_mode` | `score_limit` \| `fixed_rounds` | `score_limit` | End match by score limit or fixed rounds. |
| `target_score` | `40–200` (step `10`) | `100` | Score threshold in `score_limit` mode. |
| `fixed_rounds` | `1–12` | `4` | Round count in `fixed_rounds` mode. |
| `double_opener_penalty` | `bool` | `true` | Doubles opener's positive score if not strictly lowest. |
| `column_clear_enabled` | `bool` | `true` | Discards matching 3-card vertical columns. |

---

## Built-In Presets

| Preset ID | Name | Summary |
| :--- | :--- | :--- |
| `official-skyjo` | **Official Skyjo** | `100`-pt limit, column clears, double opener penalty. |
| `quick-skyjo` | **Quick Skyjo** | `50`-pt limit. |
| `three-round-skyjo` | **3-Round Skyjo** | Fixed 3 rounds. |
| `no-doubles` | **No Doubles** | `100`-pt limit, no opener doubling. |

---

## Visual Pack Modding

Target `"game_id": "skyjo"` to customize all `16` `card_key` slots (`val_n2`, `val_n1`, `val_0`..`val_12`, `back`). See [Visual Packs & Modding](Visual-Packs-and-Modding.md).
