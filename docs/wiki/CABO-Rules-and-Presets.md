# CABO Rules & Presets

> For screenshots, exact rule knob keys, preset IDs, and modding notes, see the dedicated **[CABO (2nd Edition)](Game-CABO.md)** page.

**offline-gaming** ships with **CABO (Official 2nd Edition)** inside `crates/game-cabo`.

## Goal & Deck

- Finish with the **lowest total score** when the match ends.
- **52 cards**, values `0` through `13`:
  - `0`: ×2 cards
  - `1`–`12`: ×4 cards each
  - `13`: ×2 cards
- Every player starts each round with **4 face-down cards** (`2×2` grid).
- Before the first turn, each player receives a **one-shot private peek** at 2 of their own cards.

## Turn Actions

On your turn, choose one of three actions:

1. **Draw from Deck**:
   - **Swap** the drawn card with one (or matching multiple) of your face-down cards, sending the replaced card(s) face-up to the Discard Pile.
   - **Discard** it immediately. If the discarded card is `7–8`, `9–10`, or `11–12`, you may trigger its special ability.
2. **Take Top Discard**:
   - Swap it with one (or matching multiple) of your face-down cards. Does **not** trigger special abilities.
3. **Call CABO**:
   - End your turn without drawing. Every other player gets **one final turn**, then all hands flip and score.

## Special Abilities (Drawn & Discarded Only)

| Cards | Ability | Effect |
| ----- | ------- | ------ |
| **7 / 8** | **Peek** | Secretly view 1 of your own face-down cards. |
| **9 / 10** | **Spy** | Secretly view 1 opponent's face-down card. |
| **11 / 12** | **Swap** | Blindly trade 1 of your own face-down cards with 1 opponent's face-down card. |

## Scoring, Kamikaze & Exact `100 → 50` Reset

- **Winning the CABO call**: If the caller holds (or ties for) the lowest hand sum, they score `0`; everyone else adds their hand sum.
- **Failed CABO call**: If another player has a strictly lower hand sum, the caller adds their hand sum **plus** the failed-CABO penalty (`+10` by default).
- **Kamikaze**: Finishing with **two `12`s and two `13`s** scores `0` for you and **`+50` for every other player**.
- **Exact `100 → 50` Reset**: Landing **exactly** on the target limit (default `100`) resets your total score back down to half (`50`).

## Strict Memory UX (Cheat-Proof!)

CABO is genuinely fun because you have to **remember** your own cards:

- Peeks and Spies arrive as one-shot `ServerMsg::PrivateReveal` events directly to your phone.
- Once dismissed, **neither the client nor the server keeps displaying that value** in subsequent `GameState` snapshots.
- All face-down cards remain strictly hidden on the server, the TV stage, and every opponent's WebSocket stream until flipped at round end.

## Configurable Rule Schema & Custom Presets

Every CABO option is exposed via `platform-core::rules::RuleFieldSchema`, meaning both the TV lobby and host phone automatically render validated controls for:

- End condition (score limit vs fixed round count)
- Target score limit (e.g., `50`, `100`, `150`)
- Failed-CABO penalty points
- Kamikaze toggle
- Exact target reset (`100 → 50`) toggle
- Individual toggles for Peek (`7/8`), Spy (`9/10`), and Swap (`11/12`)
- Multi-card matching swap & mismatch penalty settings
- Initial peek count

### Built-In & Custom Presets

Hosts can switch between built-in presets with one click in the lobby or save custom house-rule combinations (`SavePreset`) that persist locally on the host machine (ignored in Git).
