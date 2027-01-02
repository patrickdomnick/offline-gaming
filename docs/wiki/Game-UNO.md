> [Home](Home.md) · [Game Catalog & Rules](Game-Catalog-and-Rules.md) · [Visual Packs & Modding](Visual-Packs-and-Modding.md)

# UNO

*Match colors, stack action cards, swap hands, and shout UNO!*

| Property | Value |
| :--- | :--- |
| **`GAME_ID`** | `uno` |
| **Players** | `2–8` |
| **Deck Size** | `108` cards (4 colors × {one `0`, two each of `1–9`, `Skip`, `Reverse`, `Draw Two`} + 4 `Wild` + 4 `Wild Draw Four`) |
| **Crate** | [`crates/game-uno`](../../crates/game-uno) |
| **Built-In Presets** | `3` (`official-uno`, `chaos-house-rules`, `tournament-500`) |
| **Moddable `card_key`s** | `55` (see [Visual Packs & Modding](Visual-Packs-and-Modding.md)) |

---

## Screenshots

| TV Stage (`/tv`) | Phone Controller |
| :---: | :---: |
| ![UNO TV Stage](../reports/screenshots/11-uno-tv.png) | ![UNO Phone Controller](../reports/screenshots/11-uno-phone.png) |

---

## Goal & Turn Flow

Each player starts with **7 cards**. On your turn, match the active color or card number/symbol, play a **Wild** / **Wild Draw Four** to choose a new color, or draw from the deck. Empty your hand first to win the round!

Hand scoring values (when playing `target_score` mode):
- Number cards (`0–9`): face value
- `Skip`, `Reverse`, `Draw Two`: **`20` pts**
- `Wild`, `Wild Draw Four`: **`50` pts**

---

## Special Mechanics & House Rules

- **2-Player Reverse:** Acts like `Skip` (caller plays again).
- **UNO Call & Catch:** Pre-call at 2 cards or call at 1 card. When `uno_call_penalty` is enabled, forgetting leaves you catchable for **`+2` cards**.
- **Stacking (`+2` / `+4`):** Optional chaining of `Draw Two` onto `+2`, and `Wild Draw Four` onto `+4` (or `+2`).
- **Draw Until Playable:** Keep drawing until a playable card appears (or the deck runs out).
- **7–0 Hand Swap:** Playing a `7` lets you swap hands with a chosen opponent; playing a `0` rotates all hands in play direction.
- **Jump-In:** Out-of-turn play of an exact matching color + kind steals the turn (colored cards only; disabled during pending draw penalties).

---

## Configurable Rule Knobs

| Key | Type / Range | Default | Description |
| :--- | :--- | :---: | :--- |
| `scoring_mode` | `single_hand` \| `target_score` | `single_hand` | Play one round or race to a point target. |
| `target_score` | `100–1000` (step `50`) | `500` | Target score in `target_score` mode. |
| `stack_draw_two` | `bool` | `false` | Allow chaining `+2` onto `+2`. |
| `stack_draw_four` | `bool` | `false` | Allow chaining `+4` onto `+4` / `+2`. |
| `draw_until_playable` | `bool` | `false` | Keep drawing until a legal card is drawn. |
| `seven_zero_swap` | `bool` | `false` | `7` swaps hands; `0` rotates all hands. |
| `jump_in` | `bool` | `false` | Allow exact-match out-of-turn Jump-In plays. |
| `uno_call_penalty` | `bool` | `true` | Enables `+2` penalty when caught without calling UNO. |

---

## Built-In Presets

| Preset ID | Name | Summary |
| :--- | :--- | :--- |
| `official-uno` | **Official UNO** | Single hand, `+2` UNO catch penalty. |
| `chaos-house-rules` | **Chaos House Rules** | Stack `+2`/`+4`, draw until playable, `7–0` swaps, Jump-In. |
| `tournament-500` | **Tournament 500** | Official rules, first player to `500` points. |

---

## Visual Pack Modding

Target `"game_id": "uno"` to customize any of the `55` `card_key` slots (`red_0`..`yellow_draw2`, `wild`, `wild_draw4`, `back`), colors, backdrops, and `uno_called` SFX. See [Visual Packs & Modding](Visual-Packs-and-Modding.md).
