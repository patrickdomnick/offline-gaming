> [Home](Home.md) · [Game Catalog & Rules](Game-Catalog-and-Rules.md) · [Visual Packs & Modding](Visual-Packs-and-Modding.md)

# NOPE!

*Keep cards in your hand — hit zero and you're out! Last player standing wins.*

| Property | Value |
| :--- | :--- |
| **`GAME_ID`** | `nope` |
| **Players** | `2–6` |
| **Deck Size** | `104` cards (`92` base color/number + `12` action cards; toggle off for Kids/Basic `92`-card mode) |
| **Crate** | [`crates/game-nope`](../../crates/game-nope) |
| **Built-In Presets** | `3` (`official-nope`, `kids-basic`, `best-of-3`) |
| **Moddable `card_key`s** | `37` (see [Visual Packs & Modding](Visual-Packs-and-Modding.md)) |

---

## Screenshots

| TV Stage (`/tv`) | Phone Controller |
| :---: | :---: |
| ![NOPE! TV Stage](../reports/screenshots/14-nope-tv.png) | ![NOPE! Phone Controller](../reports/screenshots/14-nope-phone.png) |

---

## Deck Breakdown (104 Cards)

- **32 Single-Color cards:** 4 colors × (`1`×3, `2`×3, `3`×2)
- **60 Dual-Color cards:** 6 color pairs × (`1`×4, `2`×4, `3`×2)
- **12 Action cards:** 4 `RESET`, 4 `INVISIBLE` (1 per color), 4 `NOMINATE`

---

## Reverse-Shedding Knockout Rules

Unlike typical shedding games, **running out of cards eliminates you!**

1. Play an exact matching color-and-count set matching the topmost non-`Invisible` discard requirement.
2. Or play an action card:
   - **`RESET`:** Resets the requirement to any 1 card.
   - **`INVISIBLE`:** Passes the requirement underneath through while matching color.
   - **`NOMINATE`:** Picks a target player, color, and required count.
3. If you cannot play, draw and **Say NOPE!** (last surviving player wins the round).

**2-Player Official Adjustments:** When `starting_hand_size` is left at default `6`, 2-player matches automatically deal **`8` cards**; `two_player_double_draw` deals 2 penalty cards on a miss in 2-player games.

---

## Configurable Rule Knobs

| Key | Type / Range | Default | Description |
| :--- | :--- | :---: | :--- |
| `action_cards_enabled` | `bool` | `true` | Include the 12 action cards (`104`-card deck vs `92`-card Kids/Basic). |
| `starting_hand_size` | `5–10` | `6` | Cards dealt per player (auto-`8` for 2p when default `6`). |
| `two_player_double_draw` | `bool` | `true` | Draw 2 penalty cards on a miss in 2-player games. |
| `rounds_to_win` | `1–5` | `1` | Round wins required to take the match. |

---

## Built-In Presets

| Preset ID | Name | Summary |
| :--- | :--- | :--- |
| `official-nope` | **Official NOPE!** | `104`-card deck, 1 round win. |
| `kids-basic` | **Kids / Basic** | `92`-card deck, no action cards. |
| `best-of-3` | **Best of 3** | `104`-card deck, first to 3 round wins. |

---

## Visual Pack Modding

Target `"game_id": "nope"` to customize all `37` `card_key` slots across single-color, dual-color, and action cards. See [Visual Packs & Modding](Visual-Packs-and-Modding.md).
