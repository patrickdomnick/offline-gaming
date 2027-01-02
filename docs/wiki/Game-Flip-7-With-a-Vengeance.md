> [Home](Home.md) · [Game Catalog & Rules](Game-Catalog-and-Rules.md) · [Visual Packs & Modding](Visual-Packs-and-Modding.md)

# Flip 7: With a Vengeance (*Voll Fies*)

*Totally Evil push-your-luck with Zero Lock, negative modifiers, and vicious sabotage.*

| Property | Value |
| :--- | :--- |
| **`GAME_ID`** | `flip7-vengeance` |
| **Players** | `2–8` |
| **Deck Size** | `108` standalone cards (`89` standard numbers, `3` specials, `6` negative modifiers, `10` take-that actions) |
| **Crate** | [`crates/game-flip7-vengeance`](../../crates/game-flip7-vengeance) |
| **Built-In Presets** | `4` (`official-vengeance`, `brutal-mode`, `quick-revenge`, `three-round-chaos`) |
| **Moddable `card_key`s** | `28` (see [Visual Packs & Modding](Visual-Packs-and-Modding.md)) |

---

## Screenshots

| TV Stage (`/tv`) | Phone Controller |
| :---: | :---: |
| ![Flip 7 Vengeance TV Stage](../reports/screenshots/13-flip7-vengeance-tv.png) | ![Flip 7 Vengeance Phone Controller](../reports/screenshots/13-flip7-vengeance-phone.png) |

---

## Deck Breakdown (108 Cards)

- **89 Standard Numbers:** `1`×1 … `6`×6, `7`×6, `8`×8 … `12`×12, `13`×12
- **3 Special Numbers:** `0 (The Zero)`, `Unlucky 7`, `Lucky 13`
- **6 Negative Modifiers:** `-2`, `-4`, `-6`, `-8`, `-10`, `÷2`
- **10 Take-That Actions:** 2 each of `Just One More`, `Flip Four`, `Swap`, `Steal`, `Discard`

---

## Special *Voll Fies* Mechanics

- **The Zero (`special_zero` — Zero Lock):** Forces you to keep hitting until you hit Flip 7, draw Unlucky 7, or bust — otherwise your base score locks to **`0`**.
- **Unlucky 7 (`unlucky_7`):** Wipes your entire existing row into discard, leaving only `Unlucky 7`. Shares the duplicate slot with regular `7`.
- **Lucky 13 (`lucky_13`):** Counts as a **distinct** unique number identity alongside a regular `13` (safe pair!).
- **Negative Scoring & Brutal Mode:**
  - *Standard:* `sum(numbers) [÷2 integer division if present] - minus_total + flip7_bonus_delta` (busted/Zero-locked rows stay `0` unless altered externally).
  - *Brutal Mode:* Totals can drop below `0`, negative modifiers hit busted/Zero-locked players too, and a Flip 7 winner can **subtract `flip7_bonus` from an opponent** instead of adding it to themselves.
- **Sabotage Actions:** `Just One More` (force 1 draw), `Flip Four` (force 4 draws), `Swap` (trade two face-up cards), `Steal` (take an opponent's face-up card), `Discard` (trash a face-up card).

---

## Configurable Rule Knobs

| Key | Type / Range | Default | Description |
| :--- | :--- | :---: | :--- |
| `end_mode` | `score_limit` \| `fixed_rounds` | `score_limit` | End match by target score or fixed rounds. |
| `target_score` | `50–500` (step `25`) | `200` | Score goal in `score_limit` mode. |
| `fixed_rounds` | `1–15` | `5` | Round count in `fixed_rounds` mode. |
| `flip7_bonus` | `5–40` (step `5`) | `15` | Flip 7 bonus (or opponent penalty in Brutal Mode). |
| `brutal_mode` | `bool` | `false` | Enables negative totals, penalties on busted rows, and retaliatory Flip 7. |

---

## Built-In Presets

| Preset ID | Name | Summary |
| :--- | :--- | :--- |
| `official-vengeance` | **Official Vengeance** | `200`-pt race, `+15` bonus, non-negative totals. |
| `brutal-mode` | **Brutal Mode** | `200`-pt showdown with full negative/retaliatory penalties. |
| `quick-revenge` | **Quick Revenge** | `100`-pt Brutal Mode. |
| `three-round-chaos` | **3-Round Chaos** | Fixed 3 Brutal Mode rounds. |

---

## Visual Pack Modding

Target `"game_id": "flip7-vengeance"` to customize all `28` `card_key` slots including `special_zero`, `unlucky_7`, `lucky_13`, negative modifiers, and sabotage actions. See [Visual Packs & Modding](Visual-Packs-and-Modding.md).
