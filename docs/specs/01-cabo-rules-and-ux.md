# Spec 01: CABO Rules & UX

> Living specification for `crates/game-cabo` (official 2nd Edition CABO) and its phone/TV user experience.

## 1. Objective & Deck

- Players try to finish with the **lowest total score** across rounds.
- Standard 52-card CABO deck with values `0` through `13`:
  - `0`: 2 cards
  - `1`–`12`: 4 cards each
  - `13`: 2 cards
- Each player begins a round with **4 face-down cards** arranged in a 2×2 grid (`slot_index` 0..3).
- At the start of each round, players receive a **private one-shot initial peek** at **2 of their own cards** (bottom two / player-selected per preset) before play starts.

## 2. Turn Structure

On their turn, a player chooses one of:
1. **Draw from the Draw Pile**:
   - **Swap** the drawn card with 1 (or more matching, if multi-swap is enabled) of their own face-down cards, discarding the replaced card(s) face-up.
   - **Discard** the drawn card immediately — if it has a special ability (`7–8`, `9–10`, `11–12`), the player may trigger that ability.
2. **Take the Top Card of the Discard Pile**:
   - Must swap it with 1 (or matching multiple) of their own face-down cards. Does **not** trigger abilities.
3. **Call "CABO"**:
   - Ends the caller's turn without drawing and grants every other player **one final turn** before cards are flipped and scored.

## 3. Special Card Abilities (Triggered When Drawn & Discarded)

- **7 / 8 — Peek**: Secretly view 1 of your own face-down cards (`PrivateReveal` with `RevealReason::PeekOwn`).
- **9 / 10 — Spy**: Secretly view 1 of another player's face-down cards (`PrivateReveal` with `RevealReason::SpyOther`).
- **11 / 12 — Swap**: Swap 1 of your own face-down cards blindly with 1 of another player's face-down cards (neither card is revealed during the swap).

## 4. Multi-Card Matching & Penalties

- When swapping a drawn/discarded card with multiple own cards believed to share the same value:
  - If all replaced cards **actually match**, all are discarded together, shrinking the player's hand.
  - If they do **not** match, a configurable penalty applies (cards stay/return plus extra penalty card draw depending on rule settings).

## 5. Round Scoring, Kamikaze & Exact 100 → 50 Reset

- When the final turn completes, all remaining cards flip face-up and sum per player.
- **CABO Caller Check**:
  - If the caller is tied for or holds the **lowest** hand total, they score `0` (configurable) while others add their hand sum.
  - If another player has a strictly lower hand total, the caller takes their hand sum **plus** the failed-CABO penalty (default `+10`).
- **Kamikaze** (optional rule, on by default in official preset):
  - Holding **two `12`s and two `13`s** (total 50) triggers Kamikaze: the holder scores `0` and every other player scores `+50`.
- **Exact Reset (100 → 50)**:
  - Landing **exactly** on the target limit (default `100`) resets the player's total score down to half (`50`, once or repeatable per rule setting).

## 6. Strict Memory UX Contract

CABO is a **memory game**:
- Once a player closes a `PrivateReveal` (initial peek, Peek `7/8`, or Spy `9/10`), **neither the phone UI nor the server** keeps revealing that card's value in subsequent `GameState` snapshots.
- Cards remain face-down (`unknown`) on all broadcast views until discarded or revealed at round end.
- **Zero-leak invariant**: Network inspection of a phone's WebSocket stream must never expose opponent face-down values or the player's own forgotten face-down values outside a legitimate one-shot `PrivateReveal`.

## 7. Configurability & Presets

Driven by `platform-core::rules::RuleFieldSchema`, covering end condition (score limit vs fixed rounds), target score, failed-CABO penalty, Kamikaze toggle, exact-reset toggle, Peek/Spy/Swap ability toggles, initial peek count, and multi-swap penalties. Hosts can switch built-in presets or save custom house-rule presets directly from the lobby.
