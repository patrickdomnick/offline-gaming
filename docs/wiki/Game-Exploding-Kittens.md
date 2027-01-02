> [Home](Home.md) · [Game Catalog & Rules](Game-Catalog-and-Rules.md) · [Visual Packs & Modding](Visual-Packs-and-Modding.md)

# Exploding Kittens

*Draw, defuse, Nope, and sabotage until only one survivor remains.*

| Property | Value |
| :--- | :--- |
| **`GAME_ID`** | `exploding-kittens` |
| **Players** | `2–8` (auto-scales Base `56` ↔ Party Pack for `6–8p`) |
| **Deck Size** | `56` Base (`2–5p`) / Party Pack (`6–8p`) |
| **Crate** | [`crates/game-exploding-kittens`](../../crates/game-exploding-kittens) |
| **Built-In Presets** | `3` (`official-ek`, `quick-fuse`, `party-chaos`) |
| **Moddable `card_key`s** | `14` (see [Visual Packs & Modding](Visual-Packs-and-Modding.md)) |

---

## Screenshots

| TV Stage (`/tv`) | Phone Controller |
| :---: | :---: |
| ![Exploding Kittens TV Stage](../reports/screenshots/16-ek-tv.png) | ![Exploding Kittens Phone Controller](../reports/screenshots/16-ek-phone.png) |

---

## Party Pack Auto-Scaling (`6–8` Players)

- **`2–5` players:** 56-card Base deck (`46` action/cat cards, `6` Defuse total, `player_count - 1` Exploding Kittens).
- **`6–8` players:** Automatically scales to Party Pack (`92` action/cat cards, `player_count + 2` Defuse so 2 stay in the draw deck, `player_count - 1` Exploding Kittens).

---

## Turn Flow & Key Mechanics

- **Strict Untimed Turn-Based Nope/Yup Window:** Playing any Nopeable action/combo (`Attack`, `Skip`, `Favor`, `Shuffle`, `See the Future`, 2/3/5-card combos) enters `EkPhase::NopeWindow` with **no countdown timer**. Every alive opponent holding a `Nope` explicitly chooses **Nope!** (odd = cancelled, even = **"YUP!"**) or **Pass** — zero Wi-Fi race conditions or accidental timeouts.
- **Secret Defuse Re-Insertion:** Drawing an Exploding Kitten while holding a `Defuse` lets you secretly pick the exact re-insertion index (`0` = top to `deck.len()` = bottom), never leaked to TV or opponents.
- **Special Combos (`combos_enabled`):** 2-of-a-kind random steal, 3-of-a-kind named steal, and 5-different-cards discard fetch.

---

## Configurable Rule Knobs

| Key | Type / Range | Default | Description |
| :--- | :--- | :---: | :--- |
| `attack_stacking` | `bool` | `true` | Stacks pending turns when Attacking an Attacked player. |
| `combos_enabled` | `bool` | `true` | Enables 2-, 3-, and 5-card special combos. |
| `starting_hand_size` | `5–8` | `8` | Starting hand size (always includes 1 guaranteed Defuse). |
| `rounds_to_win` | `1–5` | `1` | Round wins needed to win the match. |

---

## Built-In Presets

| Preset ID | Name | Summary |
| :--- | :--- | :--- |
| `official-ek` | **Official Exploding Kittens** | Stacking attacks, combos, 8-card hands, 1 round. |
| `quick-fuse` | **Quick Fuse** | Lean 5-card starting hands. |
| `party-chaos` | **Party Chaos** | First to 3 surviving rounds. |

---

## Visual Pack Modding

Target `"game_id": "exploding-kittens"` to customize all `14` `card_key` slots (`exploding_kitten`, `defuse`, `nope`, `attack`, `skip`, `favor`, `shuffle`, `see_future`, cat cards, and `back`). See [Visual Packs & Modding](Visual-Packs-and-Modding.md).
