# Game Catalog & Rules

**offline-gaming** ships with **8 complete, deterministic, WASM-safe game modules** registered in `crates/server/src/registry.rs`. Every game implements `platform-core::GameModule`, exposes a declarative `RuleFieldSchema` for automatic lobby rule editors, ships built-in presets, supports local custom presets, projects a universal `TableSceneSpec` for the Bevy 3D TV renderer, and accepts zero-code [Visual Packs](Visual-Packs-and-Modding.md).

---

## Room Capacity & Seat Switching

- **Platform Hard Cap (`MAX_ROOM_SEATS`):** **`8` seated players** across the server, phone UI, and 3D TV ring (`crates/platform-core/src/protocol.rs`).
- **Auto-Demote / Auto-Promote on Game Switch:** When the Host switches games in the lobby:
  - Switching to a smaller-cap game (e.g., 8-player `uno` → 4-player `cabo`) removes excess **bots first** (from the back), then demotes excess **human players** (preferring non-host seats from the back) to **Spectator**.
  - Switching to a larger-cap game (e.g., 4-player `cabo` → 8-player `flip7`) automatically promotes waiting **Spectators** into open player seats in join order.
  - Late joiners during an active match enter as **Spectators** with strictly redacted `viewer: None` views and auto-promote when returning to the lobby.

---

## Overview Table

| `GAME_ID` | Display Name | Players | Deck Size | Moddable `card_key`s | Built-In Presets |
| :--- | :--- | :---: | :---: | :---: | :---: |
| `cabo` | **[CABO (2nd Edition)](Game-CABO.md)** | 2–4 | 52 | 15 | 4 |
| `uno` | **[UNO](Game-UNO.md)** | 2–8 | 108 | 55 | 3 |
| `flip7` | **[Flip 7](Game-Flip-7.md)** | 2–8 | 94 | 23 | 4 |
| `flip7-vengeance` | **[Flip 7: With a Vengeance](Game-Flip-7-With-a-Vengeance.md)** | 2–8 | 108 | 28 | 4 |
| `nope` | **[NOPE!](Game-NOPE.md)** | 2–6 | 104 (92 basic) | 37 | 3 |
| `skyjo` | **[Skyjo](Game-Skyjo.md)** | 2–8 | 150 | 16 | 4 |
| `exploding-kittens` | **[Exploding Kittens](Game-Exploding-Kittens.md)** | 2–8 | 56 Base / Party Pack (6–8p) | 14 | 3 |
| `wizard` | **[Wizard](Game-Wizard.md)** | 3–6 | 60 Base / 67 Anniversary | 62 | 4 |

---

## 1. [`cabo`](Game-CABO.md) — CABO (2nd Edition)

*Bluff, peek, spy, and swap your way to the lowest hand.*

- **Players:** `2–4` · **Deck:** `52` cards (`0`×2, `1–12`×4 each, `13`×2) · **Crate:** `crates/game-cabo`
- **Core Loop:** Each player receives 4 face-down cards and performs a one-shot private initial peek at 2 cards. On your turn: **Draw from Deck** (exchange with 1 or matching multiple cards, or discard and trigger `7–8` **Peek**, `9–10` **Spy**, or `11–12` **Swap**), **Take Top Discard** (exchange face-up, no ability), or **Call CABO** (everyone else takes 1 final turn).
- **Special Mechanics:**
  - **Strict Memory UX:** Peeks/Spies arrive as one-shot `PrivateReveal` events — never stored or resent in `GameState`.
  - **Matching Multi-Card Exchange & Mismatch Penalty:** Exchanging multiple cards that match sends them all to discard and replaces them with 1 card. Mismatching returns the attempted cards face-up and appends the drawn card to your hand (face-down from deck, face-up from discard).
  - **Kamikaze:** Finishing with `[12, 12, 13, 13]` scores `0` for you and `50` for every opponent.
  - **Exact Score Reset:** Landing exactly on `target_score` (default `100`) resets you down to `exact_reset_target` (default `50`), capped at `max_resets_per_game`.
- **Configurable Rule Knobs:** `end_mode` (`score_limit` | `fixed_rounds`), `target_score` (`20–300`, step `5`, default `100`), `fixed_rounds` (`1–20`, default `5`), `cabo_fail_penalty` (`0–50`, step `5`, default `10`), `exact_reset_enabled` (default `true`), `exact_reset_target` (`0–150`, step `5`, default `50`), `max_resets_per_game` (`1–10`, default `1`), `kamikaze_enabled` (default `true`).
- **Built-In Presets:**
  - `official-2nd-ed` — **Official CABO 2nd Edition** (100-pt limit, +10 fail penalty, 1× `100→50` reset, Kamikaze)
  - `quick-party` — **Quick Party** (50-pt limit, no reset)
  - `three-round-blitz` — **3-Round Showdown** (exactly 3 rounds)
  - `high-stakes` — **High Stakes** (150-pt limit, +20 fail penalty, 2× `150→75` resets)

See [CABO Rules & Presets](CABO-Rules-and-Presets.md) for the standalone quick-reference sheet.

---

## 2. [`uno`](Game-UNO.md) — UNO

*Match colors, stack action cards, swap hands, and shout UNO!*

- **Players:** `2–8` · **Deck:** `108` cards (4 colors × {one `0`, two each of `1–9`, `Skip`, `Reverse`, `Draw Two`} + 4 `Wild` + 4 `Wild Draw Four`) · **Crate:** `crates/game-uno`
- **Core Loop:** 7-card starting hands. Match the active color or card kind/number, play Wilds to pick the color, and empty your hand first. Point values for hand scoring: numbers face value, `Skip`/`Reverse`/`+2` = `20`, `Wild`/`+4` = `50`.
- **Special Mechanics & House Rules:**
  - **2-Player Reverse:** Acts like `Skip` (caller goes again).
  - **UNO Call & Catch:** Pre-call at 2 cards or call at 1 card; forgetting when `uno_call_penalty` is on leaves you catchable for `+2` cards.
  - **Stacking (`+2` / `+4`):** Optional chaining of Draw Two onto `+2`, and Wild Draw Four onto `+4` (or `+2`).
  - **Draw Until Playable:** Keep drawing until a playable card appears (or deck runs dry).
  - **7–0 Hand Swap:** Playing a `7` swaps hands with a chosen opponent; playing a `0` rotates all hands in play direction.
  - **Jump-In:** Out-of-turn exact same color + kind play steals the turn (colored cards only; blocked during pending draw penalties).
- **Configurable Rule Knobs:** `scoring_mode` (`single_hand` | `target_score`), `target_score` (`100–1000`, step `50`, default `500`), `stack_draw_two` (default `false`), `stack_draw_four` (default `false`), `draw_until_playable` (default `false`), `seven_zero_swap` (default `false`), `jump_in` (default `false`), `uno_call_penalty` (default `true`).
- **Built-In Presets:**
  - `official-uno` — **Official UNO** (single hand, +2 UNO catch penalty)
  - `chaos-house-rules` — **Chaos House Rules** (stack `+2`/`+4`, draw until playable, 7–0 swaps, Jump-In)
  - `tournament-500` — **Tournament 500** (official rules, first to 500 points)

---

## 3. [`flip7`](Game-Flip-7.md) — Flip 7

*Press your luck to flip seven unique cards without busting.*

- **Players:** `2–8` · **Deck:** `94` cards (79 Number cards: one `0`, one `1`, two `2`s … twelve `12`s; 6 Modifiers: `+2`, `+4`, `+6`, `+8`, `+10`, `×2`; 9 Actions: 3 `Freeze`, 3 `Flip Three`, 3 `Second Chance`) · **Crate:** `crates/game-flip7`
- **Core Loop:** Open-table push-your-luck. Hit to draw a card or Stay to bank your line. Drawing a duplicate Number card **busts** you for `0` points unless shielded by `Second Chance`. Hitting **7 distinct Number cards** ends the round immediately with the Flip 7 bonus.
- **Scoring:** `sum(numbers) × (2 if ×2 else 1) + sum(+modifiers) + (flip7_bonus if 7 distinct numbers)`. Busted rows score `0`.
- **Action Cards:** `Freeze` locks a target player's current row and ends their round. `Flip Three` forces a target player to draw 3 cards sequentially (interruptible by bust or Flip 7). `Second Chance` shields against one duplicate bust.
- **Configurable Rule Knobs:** `end_mode` (`score_limit` | `fixed_rounds`), `target_score` (`50–500`, step `25`, default `200`), `fixed_rounds` (`1–15`, default `5`), `flip7_bonus` (`5–40`, step `5`, default `15`), `allow_self_target_actions` (default `true`).
- **Built-In Presets:**
  - `official-flip7` — **Official Flip 7** (200-pt race, +15 bonus)
  - `quick-flip7` — **Quick Flip 7** (100-pt match)
  - `three-round-sprint` — **3-Round Sprint** (3 fixed rounds)
  - `mega-bonus` — **Mega Bonus** (250-pt race, +30 Flip 7 bonus)

---

## 4. [`flip7-vengeance`](Game-Flip-7-With-a-Vengeance.md) — Flip 7: With a Vengeance (*Voll Fies*)

*Totally Evil push-your-luck with Zero Lock, negative modifiers, and vicious sabotage.*

- **Players:** `2–8` · **Deck:** `108` standalone cards:
  - **89 Standard Numbers:** `1`×1 … `6`×6, `7`×6, `8`×8 … `12`×12, `13`×12
  - **3 Special Numbers:** `0 (The Zero)`, `Unlucky 7`, `Lucky 13`
  - **6 Negative Modifiers:** `-2`, `-4`, `-6`, `-8`, `-10`, `÷2`
  - **10 Take-That Actions:** 2 each of `Just One More`, `Flip Four`, `Swap`, `Steal`, `Discard`
- **Crate:** `crates/game-flip7-vengeance`
- **Special *Voll Fies* Mechanics:**
  - **The Zero (`special_zero` — Zero Lock):** Forces you to keep hitting until you achieve Flip 7, draw Unlucky 7, or bust; otherwise base score locks to `0`.
  - **Unlucky 7 (`unlucky_7`):** Wipes your entire existing card line into discard, leaving only `Unlucky 7`. Shares the duplicate slot with regular `7`.
  - **Lucky 13 (`lucky_13`):** Counts as a **distinct** unique number identity alongside a regular `13` (safe pair!).
  - **Negative Scoring & Brutal Mode:** Normal mode scores `sum(numbers) [÷2 integer division if present] - minus_total + flip7_bonus_delta` (busted/Zero-locked rows stay `0` unless affected by external delta). Enabling **Brutal Mode** allows totals to go below `0`, applies negative modifiers even to busted/Zero-locked players, lets negative modifiers target busted players, and lets a Flip 7 winner **subtract `flip7_bonus` from an opponent** instead of adding it to themselves.
  - **Sabotage Actions:** `Just One More` (force 1 draw), `Flip Four` (force 4 draws), `Swap` (trade two face-up cards), `Steal` (take an opponent's face-up card), `Discard` (trash a face-up card).
- **Configurable Rule Knobs:** `end_mode` (`score_limit` | `fixed_rounds`), `target_score` (`50–500`, step `25`, default `200`), `fixed_rounds` (`1–15`, default `5`), `flip7_bonus` (`5–40`, step `5`, default `15`), `brutal_mode` (default `false`).
- **Built-In Presets:**
  - `official-vengeance` — **Official Vengeance** (200-pt race, +15 bonus, non-negative totals)
  - `brutal-mode` — **Brutal Mode** (200-pt showdown, negative totals, penalties on busted players, retaliatory Flip 7)
  - `quick-revenge` — **Quick Revenge** (100-pt Brutal Mode)
  - `three-round-chaos` — **3-Round Chaos** (3 Brutal Mode rounds)

---

## 5. [`nope`](Game-NOPE.md) — NOPE!

*Keep cards in your hand — hit zero and you're out! Last player standing wins.*

- **Players:** `2–6` · **Deck:** `104` cards (`92` base color/number cards + `12` action cards; toggle off for Kids/Basic 92-card mode) · **Crate:** `crates/game-nope`
  - **32 Single-Color cards:** 4 colors × (`1`×3, `2`×3, `3`×2)
  - **60 Dual-Color cards:** 6 color pairs × (`1`×4, `2`×4, `3`×2)
  - **12 Action cards:** 4 `RESET`, 4 `INVISIBLE` (1 per color), 4 `NOMINATE`
- **Reverse-Shedding Knockout:** Unlike traditional shedding games, running out of cards **eliminates you**! Play exact matching color-and-count sets matching the topmost non-`Invisible` discard requirement, play an action card (`RESET` resets to any 1 card, `INVISIBLE` passes the requirement underneath while matching color, `NOMINATE` picks target + color + count), or draw and **Say NOPE!** if stuck. Last surviving player wins the round.
- **2-Player Official Adjustments:** When `starting_hand_size` is left at default `6`, 2-player matches automatically deal **`8` cards**; `two_player_double_draw` deals 2 penalty cards on a miss in 2-player games.
- **Configurable Rule Knobs:** `action_cards_enabled` (default `true`), `starting_hand_size` (`5–10`, default `6`), `two_player_double_draw` (default `true`), `rounds_to_win` (`1–5`, default `1`).
- **Built-In Presets:**
  - `official-nope` — **Official NOPE!** (104-card deck, 1 round win)
  - `kids-basic` — **Kids / Basic** (92-card deck, no action cards)
  - `best-of-3` — **Best of 3** (104-card deck, first to 3 round wins)

---

## 6. [`skyjo`](Game-Skyjo.md) — Skyjo

*Flip, swap, clear matching columns, and chase the lowest score.*

- **Players:** `2–8` · **Deck:** `150` cards (`-2`×5, `-1`×10, `0`×15, `1–12`×10 each) · **Crate:** `crates/game-skyjo`
- **3×4 Grid & Core Loop:** Every player has a **12-card (`3 rows × 4 cols`)** grid, starting face-down. Reveal 2 cards initially; highest visible sum starts (or lowest/first order per round). Each turn: **Draw from Deck** (swap into any grid slot, or discard and flip a face-down slot) or **Take Top Discard** (must swap into a grid slot).
- **Special Mechanics:**
  - **Column Clear (`column_clear_enabled`):** Three matching face-up cards in the same vertical column are immediately discarded from your grid (worth `0`).
  - **Double Opener Penalty (`double_opener_penalty`):** The first player to reveal all remaining slots triggers one final turn for everyone else. If that opener does not hold the strictly lowest positive round score, their round score is **doubled**.
- **Configurable Rule Knobs:** `end_mode` (`score_limit` | `fixed_rounds`), `target_score` (`40–200`, step `10`, default `100`), `fixed_rounds` (`1–12`, default `4`), `double_opener_penalty` (default `true`), `column_clear_enabled` (default `true`).
- **Built-In Presets:**
  - `official-skyjo` — **Official Skyjo** (100-pt limit, column clears, double opener penalty)
  - `quick-skyjo` — **Quick Skyjo** (50-pt limit)
  - `three-round-skyjo` — **3-Round Skyjo** (3 fixed rounds)
  - `no-doubles` — **No Doubles** (100-pt limit, no opener doubling)

---

## 7. [`exploding-kittens`](Game-Exploding-Kittens.md) — Exploding Kittens

*Draw, defuse, Nope, and sabotage until only one survivor remains.*

- **Players:** `2–8` · **Deck:** Auto-scaling **56-card Base** / **Party Pack** · **Crate:** `crates/game-exploding-kittens`
- **Party Pack Auto-Scaling (`6–8` players):**
  - **`2–5` players:** 56-card Base deck (46 action/cat cards, 6 `Defuse` total, `player_count - 1` Exploding Kittens inserted into the draw deck).
  - **`6–8` players:** Automatically doubles to the Party Pack (92 action/cat cards, `player_count + 2` `Defuse` cards so 2 remain in the deck after dealing 1 guaranteed Defuse to each player, and `player_count - 1` Exploding Kittens).
- **Strict Untimed Turn-Based Pass / Nope Prompt:**
  - Whenever a Nopeable action or combo (`Attack`, `Skip`, `Favor`, `Shuffle`, `See the Future`, 2/3/5-card combos) is played, the game enters `EkPhase::NopeWindow` with **no countdown timer**.
  - Every alive opponent holding at least one `Nope` card is added to `awaiting_nope_players` and explicitly chooses **Nope!** (`PlayNope` — turns odd = cancelled, even = **"YUP!"**) or **Pass** (`PassNope`).
  - Playing `Nope!` resets the awaiting list (excluding the Nope actor) so others can chain `YUP!`/`NOPE!`. This works identically for phones over spotty Wi-Fi, bots, and deterministic fuzzing — zero races, zero accidental timeouts.
  - Drawing a card (`DrawCard`) cannot be Noped.
- **Secret Defuse Re-Insertion:** Drawing an Exploding Kitten with a `Defuse` lets you secretly re-insert it at any index (`0` = top of deck to `deck.len()` = bottom). The position is never leaked to TV or opponents.
- **Special Combos (`combos_enabled`):** 2-of-a-kind random steal, 3-of-a-kind named steal, and 5-different-cards discard fetch.
- **Configurable Rule Knobs:** `attack_stacking` (default `true`), `combos_enabled` (default `true`), `starting_hand_size` (`5–8`, default `8`, includes 1 Defuse), `rounds_to_win` (`1–5`, default `1`).
- **Built-In Presets:**
  - `official-ek` — **Official Exploding Kittens** (stacking attacks, combos, 8-card hands, 1 round)
  - `quick-fuse` — **Quick Fuse** (lean 5-card starting hands)
  - `party-chaos` — **Party Chaos** (first to 3 surviving rounds)

---

## 8. [`wizard`](Game-Wizard.md) — Wizard

*Predict your exact tricks every round — miss by one and pay the price.*

- **Players:** `3–6` · **Deck:** `60` cards base (4 suits × `1–13`, 4 `Wizard`, 4 `Jester`) or **`67` cards** with the 7 AMIGO Anniversary specials · **Crate:** `crates/game-wizard`
- **Round Ladder & Scoring:** Round count runs `1..=full_rounds` where `full_rounds = deck_size / player_count` (optionally capped by `max_rounds`). Exact bid scores `+(20 + 10 × tricks_won)`; missing by `d` penalizes `-10 × |tricks_won - bid|`.
- **7 AMIGO Anniversary Special Cards (`anniversary_cards`):**
  1. **Dragon (`dragon`):** Highest card in the trick — beats Wizards and everything else (except Fairy). No follow-suit constraint when led.
  2. **Fairy (`fairy`):** Beats the **Dragon** (and the entire trick when both appear together). Otherwise behaves like a low non-suit card.
  3. **Bomb (`bomb`):** Voids the trick (no one wins the trick point); the would-be winner still leads the next trick.
  4. **Werewolf (`werewolf`):** Before bidding, the holder atomically swaps Werewolf with the revealed trump card (`WerewolfSwap`) and picks the new trump suit (or No Trump).
  5. **Juggler (`juggler` — rank `7.5`):** Declares a suit when played (exact fractional rank `7.5` between `7` and `8`). After the trick resolves, every player with cards remaining simultaneously passes 1 card left (`JugglerPass`).
  6. **Cloud (`cloud` — rank `9.75`):** Declares a suit when played (exact fractional rank `9.75` between `9` and `10`). The winner of a non-bombed Cloud trick adjusts their bid by **`+1` or `-1`** (`CloudAdjust`, cannot drop below `0`).
  7. **Shapeshifter (`shapeshifter`):** Declared on play as either a **Wizard** or a **Jester**.
- **Configurable Rule Knobs:** `forbidden_even_bid` (*Screw the Dealer*, default `false`), `hidden_bidding` (simultaneous blind bids revealed once everyone locks in, default `false`), `max_rounds` (`0–20`, `0` = full match, default `0`), `anniversary_cards` (default `false`).
- **Built-In Presets:**
  - `official-wizard` — **Official Wizard** (60-card deck, full ladder, sequential bidding)
  - `screw-the-dealer` — **Screw the Dealer** (60-card deck, last bidder cannot make total bids equal tricks)
  - `quick-wizard` — **Quick Wizard** (6-round match)
  - `anniversary-chaos` — **Anniversary Chaos** (8 rounds with all 7 AMIGO Anniversary cards)
