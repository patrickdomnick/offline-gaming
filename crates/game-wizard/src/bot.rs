use crate::engine::{
    WizardState, determine_trick_winner, forbidden_bid_for_state, legal_card_indices,
};
use crate::types::{
    PlayedCard, ShapeshifterChoice, WizardAction, WizardCard, WizardPhase, WizardSuit,
};
use platform_core::PlayerId;
use rand::RngExt;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

/// Chooses an honest, legal action for `bot_id` using only information visible to that seat.
pub fn bot_decide(
    state: &mut WizardState,
    bot_id: &PlayerId,
    rng_seed: u64,
) -> Option<WizardAction> {
    let bot_idx = state.players.iter().position(|p| &p.id == bot_id)?;
    let mut rng = ChaCha8Rng::seed_from_u64(rng_seed);

    match state.phase {
        WizardPhase::WerewolfSwap => {
            if state.active_player_idx != bot_idx {
                return None;
            }
            let mut candidates = state.hands[bot_idx].clone();
            if let Some(trump_card) = state.trump_card {
                candidates.push(trump_card);
            }
            let suit = pick_strongest_suit(&candidates, false, &mut rng);
            Some(WizardAction::WerewolfSwap { suit })
        }
        WizardPhase::ChooseTrump => {
            if state.active_player_idx != bot_idx {
                return None;
            }
            let suit = pick_strongest_suit(&state.hands[bot_idx], true, &mut rng);
            Some(WizardAction::ChooseTrump { suit })
        }
        WizardPhase::Bidding => {
            if state.rules.hidden_bidding {
                if state.bids[bot_idx].is_some() {
                    return None;
                }
            } else if state.active_player_idx != bot_idx {
                return None;
            }

            let hand = &state.hands[bot_idx];
            let expected = estimate_tricks(hand, state.trump_suit);
            let mut bid = expected.round().clamp(0.0, f32::from(state.round_number)) as u8;

            if !state.rules.hidden_bidding
                && let Some(forbidden) = forbidden_bid_for_state(state)
                && bid == forbidden
            {
                if bid > 0 {
                    bid -= 1;
                } else if bid < state.round_number {
                    bid += 1;
                }
            }

            Some(WizardAction::PlaceBid { bid })
        }
        WizardPhase::Playing => {
            if state.active_player_idx != bot_idx {
                return None;
            }
            let hand = &state.hands[bot_idx];
            let legal = legal_card_indices(hand, &state.current_trick);
            if legal.is_empty() {
                return None;
            }

            let bid = state.bids[bot_idx].unwrap_or(0);
            let won = state.tricks_won[bot_idx];
            let needs_tricks = won < bid;

            let mut best_action: Option<WizardAction> = None;
            let mut best_score = f32::NEG_INFINITY;

            for &card_idx in &legal {
                let card = hand[card_idx];
                let (declared_suit, shapeshifter_as) =
                    choose_card_options(card, hand, state.trump_suit, needs_tricks, &mut rng);

                let mut simulated = state.current_trick.clone();
                simulated.push(PlayedCard {
                    player_idx: bot_idx,
                    card,
                    declared_suit,
                    shapeshifter_as,
                });
                let outcome = determine_trick_winner(&simulated, state.trump_suit);
                let currently_winning = outcome.would_be_winner_idx == bot_idx;
                let trick_complete = simulated.len() == state.players.len();
                let would_earn_point = currently_winning && !outcome.bombed;

                let mut score = if needs_tricks {
                    if would_earn_point {
                        let base = if trick_complete { 100.0 } else { 70.0 };
                        // Prefer spending the weakest winning card to save Dragon/Wizard.
                        base - card_power_cost(
                            card,
                            state.trump_suit,
                            declared_suit,
                            shapeshifter_as,
                        )
                    } else if outcome.bombed {
                        15.0 - card_power_cost(
                            card,
                            state.trump_suit,
                            declared_suit,
                            shapeshifter_as,
                        )
                    } else {
                        // Dump weak losers when unable to win.
                        -card_power_cost(card, state.trump_suit, declared_suit, shapeshifter_as)
                    }
                } else if outcome.bombed {
                    // Bomb saves us from taking an unwanted trick.
                    90.0
                } else if !currently_winning {
                    let base = if trick_complete { 100.0 } else { 65.0 };
                    // Dump highest dangerous card safely when not winning.
                    base + dump_risk_value(card, state.trump_suit)
                } else {
                    // Avoid taking unwanted tricks; if forced to win, spend lowest winner.
                    -50.0 - card_power_cost(card, state.trump_suit, declared_suit, shapeshifter_as)
                };

                score += rng.random_range(0.0..0.05);

                if score > best_score {
                    best_score = score;
                    best_action = Some(WizardAction::PlayCard {
                        card_index: card_idx,
                        declared_suit,
                        shapeshifter_as,
                    });
                }
            }

            best_action
        }
        WizardPhase::JugglerPass => {
            if state.hands[bot_idx].is_empty() || state.juggler_passes[bot_idx].is_some() {
                return None;
            }
            let bid = state.bids[bot_idx].unwrap_or(0);
            let won = state.tricks_won[bot_idx];
            let needs_tricks = won < bid;

            let mut best_idx = 0;
            let mut best_score = f32::NEG_INFINITY;
            for (idx, &card) in state.hands[bot_idx].iter().enumerate() {
                let value = card_retention_value(card, state.trump_suit);
                let score = if needs_tricks { -value } else { value } + rng.random_range(0.0..0.05);
                if score > best_score {
                    best_score = score;
                    best_idx = idx;
                }
            }

            Some(WizardAction::JugglerPass {
                card_index: best_idx,
            })
        }
        WizardPhase::CloudAdjust => {
            if state.active_player_idx != bot_idx {
                return None;
            }
            let current_bid = state.bids[bot_idx].unwrap_or(0);
            if current_bid == 0 {
                return Some(WizardAction::CloudAdjust { delta: 1 });
            }
            let tricks_won = state.tricks_won[bot_idx];
            let remaining = estimate_tricks(&state.hands[bot_idx], state.trump_suit);
            let target = f32::from(tricks_won) + remaining;
            let delta = if target >= f32::from(current_bid) {
                1
            } else {
                -1
            };
            Some(WizardAction::CloudAdjust { delta })
        }
        WizardPhase::RoundEnd | WizardPhase::GameOver => None,
    }
}

fn pick_strongest_suit(
    hand: &[WizardCard],
    must_pick_suit: bool,
    rng: &mut ChaCha8Rng,
) -> Option<WizardSuit> {
    let mut weights = [0i32; 4];
    let mut total_suit_cards = 0usize;

    for &card in hand {
        if let Some((suit, rank)) = card.suit_and_rank() {
            let idx = suit_index(suit);
            weights[idx] += 10 + i32::from(rank);
            total_suit_cards += 1;
        }
    }

    if total_suit_cards == 0 && !must_pick_suit {
        return None;
    }

    let max_weight = *weights.iter().max().unwrap_or(&0);
    let tied: Vec<WizardSuit> = WizardSuit::ALL
        .into_iter()
        .filter(|&s| weights[suit_index(s)] == max_weight)
        .collect();
    Some(tied[rng.random_range(0..tied.len())])
}

fn suit_index(suit: WizardSuit) -> usize {
    match suit {
        WizardSuit::Red => 0,
        WizardSuit::Yellow => 1,
        WizardSuit::Green => 2,
        WizardSuit::Blue => 3,
    }
}

fn estimate_tricks(hand: &[WizardCard], trump_suit: Option<WizardSuit>) -> f32 {
    let mut total = 0.0f32;
    for &card in hand {
        total += match card {
            WizardCard::Dragon => 1.0,
            WizardCard::Wizard => 0.95,
            WizardCard::Shapeshifter => 0.55,
            WizardCard::Cloud => 0.5,
            WizardCard::Juggler => 0.3,
            WizardCard::Fairy | WizardCard::Bomb | WizardCard::Jester | WizardCard::Werewolf => 0.0,
            WizardCard::Suit { suit, rank } => {
                if trump_suit == Some(suit) {
                    if rank >= 10 {
                        0.85
                    } else if rank >= 6 {
                        0.5
                    } else {
                        0.2
                    }
                } else if rank == 13 {
                    0.7
                } else if rank == 12 {
                    0.5
                } else if rank == 11 {
                    0.3
                } else if rank == 10 {
                    0.15
                } else {
                    0.0
                }
            }
        };
    }
    total
}

fn choose_card_options(
    card: WizardCard,
    hand: &[WizardCard],
    trump_suit: Option<WizardSuit>,
    needs_tricks: bool,
    rng: &mut ChaCha8Rng,
) -> (Option<WizardSuit>, Option<ShapeshifterChoice>) {
    match card {
        WizardCard::Juggler | WizardCard::Cloud => {
            let suit = if needs_tricks {
                trump_suit.or_else(|| pick_strongest_suit(hand, true, rng))
            } else {
                // Pick a non-trump suit to avoid accidentally winning.
                let non_trump: Vec<WizardSuit> = WizardSuit::ALL
                    .into_iter()
                    .filter(|&s| Some(s) != trump_suit)
                    .collect();
                Some(non_trump[rng.random_range(0..non_trump.len())])
            };
            (suit, None)
        }
        WizardCard::Shapeshifter => {
            let choice = if needs_tricks {
                ShapeshifterChoice::Wizard
            } else {
                ShapeshifterChoice::Jester
            };
            (None, Some(choice))
        }
        _ => (None, None),
    }
}

fn card_power_cost(
    card: WizardCard,
    trump_suit: Option<WizardSuit>,
    declared_suit: Option<WizardSuit>,
    shapeshifter_as: Option<ShapeshifterChoice>,
) -> f32 {
    match card {
        WizardCard::Dragon => 40.0,
        WizardCard::Wizard => 32.0,
        WizardCard::Shapeshifter => match shapeshifter_as {
            Some(ShapeshifterChoice::Wizard) => 31.0,
            _ => 1.0,
        },
        WizardCard::Cloud => {
            if trump_suit.is_some() && declared_suit == trump_suit {
                24.0
            } else {
                12.0
            }
        }
        WizardCard::Juggler => {
            if trump_suit.is_some() && declared_suit == trump_suit {
                20.0
            } else {
                9.0
            }
        }
        WizardCard::Suit { suit, rank } => {
            let base = f32::from(rank);
            if trump_suit == Some(suit) {
                15.0 + base
            } else {
                base
            }
        }
        WizardCard::Fairy => 2.0,
        WizardCard::Bomb => 5.0,
        WizardCard::Jester | WizardCard::Werewolf => 1.0,
    }
}

fn dump_risk_value(card: WizardCard, trump_suit: Option<WizardSuit>) -> f32 {
    match card {
        WizardCard::Suit { suit, rank } => {
            if trump_suit == Some(suit) {
                14.0 + f32::from(rank)
            } else {
                f32::from(rank)
            }
        }
        WizardCard::Cloud => 11.0,
        WizardCard::Juggler => 8.0,
        WizardCard::Jester | WizardCard::Fairy | WizardCard::Werewolf => 2.0,
        WizardCard::Bomb => 1.0,
        WizardCard::Wizard | WizardCard::Dragon | WizardCard::Shapeshifter => 0.0,
    }
}

fn card_retention_value(card: WizardCard, trump_suit: Option<WizardSuit>) -> f32 {
    match card {
        WizardCard::Dragon => 40.0,
        WizardCard::Wizard => 35.0,
        WizardCard::Shapeshifter => 25.0,
        WizardCard::Cloud => 18.0,
        WizardCard::Juggler => 14.0,
        WizardCard::Suit { suit, rank } => {
            if trump_suit == Some(suit) {
                15.0 + f32::from(rank)
            } else {
                f32::from(rank)
            }
        }
        WizardCard::Bomb => 6.0,
        WizardCard::Fairy => 3.0,
        WizardCard::Jester | WizardCard::Werewolf => 1.0,
    }
}
