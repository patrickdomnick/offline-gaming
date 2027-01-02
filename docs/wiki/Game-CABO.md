> [Home](Home.md) · [Game Catalog & Rules](Game-Catalog-and-Rules.md) · [CABO Quick Sheet](CABO-Rules-and-Presets.md) · [Visual Packs & Modding](Visual-Packs-and-Modding.md)

# CABO (2nd Edition)

*Bluff, peek, spy, and swap your way to the lowest hand.*

| Property | Value |
| :--- | :--- |
| **`GAME_ID`** | `cabo` |
| **Players** | `2–4` (excess players demote to Spectator automatically) |
| **Deck Size** | `52` cards (`0`×2, `1–12`×4 each, `13`×2) |
| **Crate** | [`crates/game-cabo`](../../crates/game-cabo) |
| **Built-In Presets** | `4` (`official-2nd-ed`, `quick-party`, `three-round-blitz`, `high-stakes`) |
| **Moddable `card_key`s** | `15` (see [Visual Packs & Modding](Visual-Packs-and-Modding.md)) |

---

## Screenshots

| TV Lobby (QR + Rules) | Active TV Stage (`/tv`) | TV Final Showdown & Podium |
| :---: | :---: | :---: |
| ![CABO TV Lobby](../reports/screenshots/03-tv-lobby-players.png) | ![CABO TV Active Game](../reports/screenshots/06-tv-active-game.png) | ![CABO TV Round Podium](../reports/screenshots/07-tv-round-podium.png) |

| Phone Active Table | Hold-to-Peek Strict Memory | Phone Round Summary |
| :---: | :---: | :---: |
| ![CABO Phone Active Table](../reports/screenshots/05-phone-active-table.png) | ![CABO Hold to Peek](../reports/screenshots/04-phone-hold-peek.png) | ![CABO Phone Round Summary](../reports/screenshots/08-phone-round-summary.png) |

---

## Goal & Setup

Finish with the **lowest total score** when the match ends. Each player starts every round with **4 face-down cards** (`2×2` grid) and receives a **one-shot private peek** at 2 of their own cards (`initial_peek_count`).

---

## Turn Actions

On your turn, choose one action:

1. **Draw from Deck**:
   - **Exchange** with 1 (or matching multiple) of your face-down cards — replaced card(s) go face-up to Discard.
   - **Discard** immediately. If the discarded card is `7–8`, `9–10`, or `11–12`, you may trigger its special ability.
2. **Take Top Discard**:
   - Exchange face-up with 1 (or matching multiple) of your cards. Does **not** trigger special abilities.
3. **Call CABO**:
   - End your turn without drawing. Every other player gets **one final turn**, then all hands flip and score.

---

## Special Abilities & Mechanics

| Cards | Ability | Effect |
| :--- | :--- | :--- |
| **`7` / `8`** | **Peek** | Secretly view 1 of your own face-down cards (one-shot `PrivateReveal`). |
| **`9` / `10`** | **Spy** | Secretly view 1 opponent's face-down card (one-shot `PrivateReveal`). |
| **`11` / `12`** | **Swap** | Blindly trade 1 of your own face-down cards with 1 opponent's face-down card. |

- **Strict Memory UX:** Peeks and Spies are delivered once as `ServerMsg::PrivateReveal` events and are never persisted or resent in `GameState`.
- **Matching Multi-Card Exchange & Mismatch Penalty:** Matching multiples collapse into 1 replacement card; mismatching returns the attempted cards face-up and appends the drawn card to your hand.
- **Kamikaze:** Finishing with `[12, 12, 13, 13]` scores **`0`** for you and **`50`** for every opponent.
- **Exact Score Reset:** Landing *exactly* on `target_score` (default `100`) resets you down to `exact_reset_target` (`50`), capped at `max_resets_per_game`.
- **Failed CABO Penalty:** If another player has a strictly lower hand sum, the caller takes their hand sum **plus** `cabo_fail_penalty` (default `+10`).

---

## Configurable Rule Knobs

| Key | Type / Range | Default | Description |
| :--- | :--- | :---: | :--- |
| `end_mode` | `score_limit` \| `fixed_rounds` | `score_limit` | End match by score limit or fixed round count. |
| `target_score` | `20–300` (step `5`) | `100` | Score threshold triggering game end. |
| `fixed_rounds` | `1–20` | `5` | Number of rounds when `end_mode = fixed_rounds`. |
| `cabo_fail_penalty` | `0–50` (step `5`) | `10` | Penalty added on a failed CABO call. |
| `exact_reset_enabled` | `bool` | `true` | Enables exact target score reset (e.g., `100 → 50`). |
| `exact_reset_target` | `0–150` (step `5`) | `50` | Score you reset down to on exact hit. |
| `max_resets_per_game` | `1–10` | `1` | Maximum resets allowed per player per match. |
| `kamikaze_enabled` | `bool` | `true` | Enables the `[12, 12, 13, 13]` Kamikaze win condition. |

---

## Built-In Presets

| Preset ID | Name | Summary |
| :--- | :--- | :--- |
| `official-2nd-ed` | **Official CABO 2nd Edition** | `100`-pt limit, `+10` fail penalty, 1× `100→50` reset, Kamikaze enabled. |
| `quick-party` | **Quick Party** | `50`-pt limit, no exact reset. |
| `three-round-blitz` | **3-Round Showdown** | Fixed 3 rounds. |
| `high-stakes` | **High Stakes** | `150`-pt limit, `+20` fail penalty, 2× `150→75` resets. |

---

## Visual Pack Modding

Create a pack targeting `"game_id": "cabo"` (or `"*"` for universal packs) to override all `15` `card_key` slots (`back`, `rank_0`..`rank_13`), theme colors, fonts, strings, and SFX. See [Visual Packs & Modding](Visual-Packs-and-Modding.md).
