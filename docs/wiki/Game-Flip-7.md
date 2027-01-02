> [Home](Home.md) · [Game Catalog & Rules](Game-Catalog-and-Rules.md) · [Visual Packs & Modding](Visual-Packs-and-Modding.md)

# Flip 7

*Press your luck to flip seven unique number cards without busting.*

| Property | Value |
| :--- | :--- |
| **`GAME_ID`** | `flip7` |
| **Players** | `2–8` |
| **Deck Size** | `94` cards (`79` numbers: one `0`, one `1`, two `2`s … twelve `12`s; `6` modifiers: `+2/+4/+6/+8/+10/×2`; `9` actions: 3× `Freeze`, 3× `Flip Three`, 3× `Second Chance`) |
| **Crate** | [`crates/game-flip7`](../../crates/game-flip7) |
| **Built-In Presets** | `4` (`official-flip7`, `quick-flip7`, `three-round-sprint`, `mega-bonus`) |
| **Moddable `card_key`s** | `23` (see [Visual Packs & Modding](Visual-Packs-and-Modding.md)) |

---

## Screenshots

| TV Stage (`/tv`) | Phone Controller |
| :---: | :---: |
| ![Flip 7 TV Stage](../reports/screenshots/12-flip7-tv.png) | ![Flip 7 Phone Controller](../reports/screenshots/12-flip7-phone.png) |

---

## Goal & Turn Flow

Open-table push-your-luck! On your turn, choose to **Hit** (draw a card face-up into your row) or **Stay** (lock in your current row and bank your points for the round).

- Drawing a **duplicate Number card** **busts** you for **`0` points** unless protected by a **Second Chance** card.
- Flipping **7 distinct Number cards** immediately ends the round and awards the **Flip 7 bonus** (`+15` by default).

---

## Scoring & Action Cards

$$\text{Round Score} = \text{sum}(\text{numbers}) \times (2 \text{ if } \times 2 \text{ else } 1) + \text{sum}(+\text{modifiers}) + (\text{flip7\_bonus if 7 distinct numbers})$$

Busted rows score **`0`**.

| Action Card | Copies | Effect |
| :--- | :---: | :--- |
| **Freeze** | 3 | Locks a target player's current row and ends their round immediately. |
| **Flip Three** | 3 | Forces a target player to draw 3 cards sequentially (stops early on bust or Flip 7). |
| **Second Chance** | 3 | Shields you against one duplicate-number bust. |

---

## Configurable Rule Knobs

| Key | Type / Range | Default | Description |
| :--- | :--- | :---: | :--- |
| `end_mode` | `score_limit` \| `fixed_rounds` | `score_limit` | End match by target score or fixed rounds. |
| `target_score` | `50–500` (step `25`) | `200` | Score goal in `score_limit` mode. |
| `fixed_rounds` | `1–15` | `5` | Round count in `fixed_rounds` mode. |
| `flip7_bonus` | `5–40` (step `5`) | `15` | Bonus points for hitting 7 distinct numbers. |
| `allow_self_target_actions` | `bool` | `true` | Allows targeting yourself with Freeze / Flip Three. |

---

## Built-In Presets

| Preset ID | Name | Summary |
| :--- | :--- | :--- |
| `official-flip7` | **Official Flip 7** | `200`-pt race, `+15` Flip 7 bonus. |
| `quick-flip7` | **Quick Flip 7** | `100`-pt match. |
| `three-round-sprint` | **3-Round Sprint** | Fixed 3 rounds. |
| `mega-bonus` | **Mega Bonus** | `250`-pt race, `+30` Flip 7 bonus. |

---

## Visual Pack Modding

Target `"game_id": "flip7"` to reskin all `23` `card_key` slots (`num_0`..`num_12`, `mod_plus2`..`mod_x2`, `act_freeze`, `act_flip3`, `act_second_chance`, `back`). See [Visual Packs & Modding](Visual-Packs-and-Modding.md).
