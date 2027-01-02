> [Home](Home.md) · [Game Catalog & Rules](Game-Catalog-and-Rules.md) · [Visual Packs & Modding](Visual-Packs-and-Modding.md)

# Wizard

*Predict your exact tricks every round — miss by one and pay the price.*

| Property | Value |
| :--- | :--- |
| **`GAME_ID`** | `wizard` |
| **Players** | `3–6` |
| **Deck Size** | `60` Base (4 suits × `1–13`, 4 `Wizard`, 4 `Jester`) / **`67` AMIGO Anniversary** |
| **Crate** | [`crates/game-wizard`](../../crates/game-wizard) |
| **Built-In Presets** | `4` (`official-wizard`, `screw-the-dealer`, `quick-wizard`, `anniversary-chaos`) |
| **Moddable `card_key`s** | `62` (see [Visual Packs & Modding](Visual-Packs-and-Modding.md)) |

---

## Screenshots

| TV Stage (`/tv`) | Phone Controller |
| :---: | :---: |
| ![Wizard TV Stage](../reports/screenshots/17-wizard-tv.png) | ![Wizard Phone Controller](../reports/screenshots/17-wizard-phone.png) |

---

## Goal, Round Ladder & Scoring

Rounds deal `1..=full_rounds` cards where `full_rounds = deck_size / player_count` (optionally capped by `max_rounds`).

- **Exact bid:** `+(20 + 10 × tricks_won)`
- **Missed bid:** `-10 × |tricks_won - bid|`

---

## 7 AMIGO Anniversary Special Cards (`anniversary_cards`)

| Card | Special Rule |
| :--- | :--- |
| **Dragon** (`dragon`) | Highest card in the trick — beats Wizards and everything else (except Fairy). No follow-suit constraint when led. |
| **Fairy** (`fairy`) | Beats the **Dragon** (and the trick when both appear). Otherwise acts like a low non-suit card. |
| **Bomb** (`bomb`) | Voids the trick (no one scores the trick point); would-be winner still leads next. |
| **Werewolf** (`werewolf`) | Before bidding, swap Werewolf with the revealed trump card (`WerewolfSwap`) and choose the new trump suit (or No Trump). |
| **Juggler** (`juggler`, rank `7.5`) | Declares a suit when played. After trick resolves, everyone with cards remaining passes 1 card left (`JugglerPass`). |
| **Cloud** (`cloud`, rank `9.75`) | Declares a suit when played. Winner of a non-bombed Cloud trick adjusts their bid by **`+1` or `-1`** (`CloudAdjust`, min `0`). |
| **Shapeshifter** (`shapeshifter`) | Declared on play as either a **Wizard** or a **Jester**. |

---

## Configurable Rule Knobs

| Key | Type / Range | Default | Description |
| :--- | :--- | :---: | :--- |
| `forbidden_even_bid` | `bool` | `false` | *Screw the Dealer* — last bidder cannot make total bids equal tricks. |
| `hidden_bidding` | `bool` | `false` | Simultaneous blind bids revealed once everyone locks in. |
| `max_rounds` | `0–20` | `0` | Optional round cap (`0` = full match ladder). |
| `anniversary_cards` | `bool` | `false` | Adds the 7 AMIGO Anniversary special cards (`67`-card deck). |

---

## Built-In Presets

| Preset ID | Name | Summary |
| :--- | :--- | :--- |
| `official-wizard` | **Official Wizard** | `60`-card deck, full ladder, sequential bidding. |
| `screw-the-dealer` | **Screw the Dealer** | `60`-card deck with forbidden even total bid. |
| `quick-wizard` | **Quick Wizard** | Capped 6-round match. |
| `anniversary-chaos` | **Anniversary Chaos** | 8 rounds with all 7 AMIGO Anniversary special cards. |

---

## Visual Pack Modding

Target `"game_id": "wizard"` to customize all `62` `card_key` slots including all 4 suits (`1–13`), `wizard`, `jester`, and all 7 Anniversary specials. See [Visual Packs & Modding](Visual-Packs-and-Modding.md).
