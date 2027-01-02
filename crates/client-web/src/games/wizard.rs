use crate::components::{AvatarChip, EventTicker, ModCard, RoundControlsFooter};
use crate::games::{GamePhoneHeader, GameTvTopBar, SimpleScoreRow, SpectatorBanner, lookup_name};
use crate::state::AppState;
use game_wizard::{
    ShapeshifterChoice, WizardAction, WizardCard, WizardPhase, WizardPlayerView, WizardSuit,
    WizardTvView,
};
use leptos::prelude::*;
use platform_core::SfxCue;

fn suit_opt_label(suit: Option<WizardSuit>) -> &'static str {
    match suit {
        Some(s) => s.label(),
        None => "No Trump",
    }
}

fn suit_opt_key(suit: Option<WizardSuit>) -> &'static str {
    match suit {
        Some(s) => s.as_str(),
        None => "none",
    }
}

pub fn render_phone(state: AppState, view_json: serde_json::Value) -> AnyView {
    let Ok(v) = serde_json::from_value::<WizardPlayerView>(view_json) else {
        return view! { <div class="panel-card loading-panel">"Loading Wizard…"</div> }.into_any();
    };
    view! { <WizardPhoneView state=state view=v /> }.into_any()
}

pub fn render_tv(_state: AppState, view_json: serde_json::Value) -> AnyView {
    let Ok(v) = serde_json::from_value::<WizardTvView>(view_json) else {
        return view! { <div class="tv-boot-card">"Loading Wizard Stage…"</div> }.into_any();
    };
    view! { <WizardTvStage view=v /> }.into_any()
}

#[component]
fn WizardPhoneView(state: AppState, view: WizardPlayerView) -> impl IntoView {
    let selected_idx = RwSignal::new(Option::<usize>::None);
    let declared_suit = RwSignal::new(Option::<WizardSuit>::None);
    let shapeshifter_choice = RwSignal::new(ShapeshifterChoice::Wizard);

    let is_spectator = state.is_spectator();
    let is_host = state.is_host();
    let my_id = state.player_id.get();
    let is_my_turn = !is_spectator
        && my_id.as_ref() == Some(&view.active_player_id)
        && !matches!(view.phase, WizardPhase::RoundEnd | WizardPhase::GameOver);

    let active_name = lookup_name(
        view.players.iter().map(|p| (&p.id, p.name.as_str())),
        &view.active_player_id,
    );
    let turn_label = match view.phase {
        WizardPhase::WerewolfSwap => "WEREWOLF".to_owned(),
        WizardPhase::ChooseTrump => "CHOOSE TRUMP".to_owned(),
        WizardPhase::Bidding => "BIDDING".to_owned(),
        WizardPhase::Playing => {
            if is_my_turn {
                "YOUR TURN".to_owned()
            } else {
                format!("{active_name}'s turn")
            }
        }
        WizardPhase::JugglerPass => "JUGGLER PASS".to_owned(),
        WizardPhase::CloudAdjust => "CLOUD ADJUST".to_owned(),
        WizardPhase::RoundEnd => "ROUND OVER".to_owned(),
        WizardPhase::GameOver => "GAME OVER".to_owned(),
    };

    view! {
        <section class="table-screen game-wizard" data-testid="game-stage-wizard">
            <GamePhoneHeader
                game_id=game_wizard::GAME_ID
                default_title="Wizard"
                round_label=format!("R{}/{}", view.round_number, view.total_rounds)
                turn_label=turn_label
                is_my_turn=is_my_turn || view.juggler_pass_needed
            />
            {is_spectator.then(|| view! { <SpectatorBanner /> })}

            {if matches!(view.phase, WizardPhase::RoundEnd | WizardPhase::GameOver) {
                let is_over = view.phase == WizardPhase::GameOver;
                let winners = view.winner_ids.clone();
                view! {
                    <div class="summary-overlay-flow">
                        <div class="summary-card" data-testid="round-summary">
                            <div class="summary-header">
                                <span class="summary-eyebrow">{if is_over { "MATCH COMPLETE" } else { "ROUND COMPLETE" }}</span>
                                <h2 class="summary-title">{format!("Round {} Results", view.round_number)}</h2>
                            </div>
                            {view.last_round_summary.map(|sum| view! {
                                <div class="summary-rows">
                                    {sum.player_results.into_iter().map(|res| {
                                        let cls = if res.is_winner { "summary-player-row highlight" } else { "summary-player-row" };
                                        let d = if res.round_delta >= 0 { format!("+{}", res.round_delta) } else { res.round_delta.to_string() };
                                        view! {
                                            <div class=cls>
                                                <div class="summary-player-top">
                                                    <span class="summary-player-name">
                                                        {res.name}
                                                        {res.exact_hit.then(|| view! { <span class="sum-badge badge-good">"EXACT"</span> })}
                                                        {res.is_winner.then(|| view! { <span class="badge-crown">"WIN"</span> })}
                                                    </span>
                                                    <div class="summary-scores">
                                                        <span class="sum-raw">{format!("{}/{}", res.tricks_won, res.bid)}</span>
                                                        <span class="sum-delta">{d}</span>
                                                        <span class="sum-total">{format!("Total {}", res.new_total)}</span>
                                                    </div>
                                                </div>
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>
                            })}
                        </div>
                        <div class="panel-card">
                            <h3 class="mini-head">"Standings"</h3>
                            <div class="scoreboard-list">
                                {view.players.into_iter().enumerate().map(|(i, p)| {
                                    let is_win = winners.contains(&p.id);
                                    view! {
                                        <SimpleScoreRow
                                            rank_label=if is_win { "★".to_owned() } else { format!("#{}", i + 1) }
                                            avatar=p.avatar
                                            name=p.name
                                            is_bot=p.is_bot
                                            score_text=format!("{} pts", p.total_score)
                                            is_winner=is_win
                                        />
                                    }
                                }).collect_view()}
                            </div>
                        </div>
                        <RoundControlsFooter is_game_over=is_over is_host=is_host is_spectator=is_spectator />
                    </div>
                }.into_any()
            } else {
                let phase = view.phase;
                let trump_label = suit_opt_label(view.trump_suit);
                let trump_hex = view
                    .trump_suit
                    .map(|s| s.accent_hex().to_owned())
                    .unwrap_or_else(|| "#94a3b8".to_owned());
                let led_label = view.led_suit.map(|s| s.label()).unwrap_or("—");
                let forbidden_bid = view.forbidden_bid;
                let round_num = view.round_number;
                let legal = view.legal_card_indices.clone();
                let hand = view.hand.clone();
                let hand_for_check = hand.clone();
                let hand_for_play = hand.clone();
                let current_bid = view.current_bid;
                let tricks_won = view.tricks_won;
                let cloud_deltas = view.cloud_allowed_deltas.clone();
                let juggler_needed = view.juggler_pass_needed && !is_spectator;

                view! {
                    <div class="table-play-flow">
                        <div class="status-ribbon-row">
                            <span class="pill-chip" style=format!("border-color: {trump_hex}; color: {trump_hex};")>
                                {format!("TRUMP: {trump_label}")}
                            </span>
                            <span class="pill-chip">{format!("LED: {led_label}")}</span>
                            {current_bid.map(|b| view! {
                                <span class="pill-chip pill-good">{format!("YOU: {tricks_won}/{b}")}</span>
                            })}
                        </div>

                        <div class="opponents-strip">
                            {view.players.iter().filter(|p| my_id.as_ref() != Some(&p.id)).map(|opp| {
                                let is_active = opp.id == view.active_player_id && phase == WizardPhase::Playing;
                                let bid_txt = match opp.current_bid {
                                    Some(b) => format!("{}/{}", opp.tricks_won, b),
                                    None if opp.bid_locked => format!("{}/?", opp.tricks_won),
                                    None => format!("{}/—", opp.tricks_won),
                                };
                                let cls = if is_active { "opp-panel active-turn" } else { "opp-panel" };
                                view! {
                                    <div class=cls>
                                        <div class="opp-head">
                                            <AvatarChip avatar=opp.avatar size_class="avatar-xs" />
                                            <span class="opp-name">
                                                {opp.name.clone()}
                                                {opp.is_dealer.then(|| view! { <span class="sum-badge badge-neutral">"D"</span> })}
                                            </span>
                                            <span class="opp-score">{format!("{bid_txt} · {}p", opp.total_score)}</span>
                                        </div>
                                    </div>
                                }
                            }).collect_view()}
                        </div>

                        <div class="wizard-trick-panel panel-card">
                            <div class="field-label">{format!("Current Trick #{}", view.trick_number)}</div>
                            <div class="wizard-trick-row">
                                {view.trump_card.map(|tc| view! {
                                    <div class="trick-card-slot">
                                        <ModCard
                                            card_key=tc.card_key()
                                            label=tc.label()
                                            sublabel=Some("TRUMP".to_owned())
                                            accent_hex=Some(tc.accent_hex().to_owned())
                                            size_class="card-xs"
                                        />
                                        <span class="trick-owner">"Trump"</span>
                                    </div>
                                })}
                                {view.current_trick.into_iter().map(|pc| view! {
                                    <div class="trick-card-slot">
                                        <ModCard
                                            card_key=pc.card.card_key()
                                            label=pc.card.label()
                                            sublabel=pc.card.sublabel()
                                            accent_hex=Some(pc.card.accent_hex().to_owned())
                                            size_class="card-xs"
                                        />
                                        <span class="trick-owner">{pc.player_name}</span>
                                    </div>
                                }).collect_view()}
                            </div>
                        </div>

                        <EventTicker />

                        // Special phase prompts
                        {((phase == WizardPhase::ChooseTrump || phase == WizardPhase::WerewolfSwap) && is_my_turn).then(|| {
                            let is_ww = phase == WizardPhase::WerewolfSwap;
                            let opts = [
                                Some(WizardSuit::Red),
                                Some(WizardSuit::Yellow),
                                Some(WizardSuit::Green),
                                Some(WizardSuit::Blue),
                                None,
                            ];
                            view! {
                                <div class="sub-picker-panel" data-testid="wizard-trump-picker">
                                    <div class="sub-picker-head">
                                        <span>{if is_ww { "Werewolf Swap! Pick new Trump:" } else { "Dealer — Choose Trump:" }}</span>
                                    </div>
                                    <div class="target-picker-row">
                                        {opts.into_iter().map(|opt| {
                                            let test_id = if is_ww {
                                                format!("wizard-werewolf-swap-{}", suit_opt_key(opt))
                                            } else {
                                                format!("wizard-trump-{}", suit_opt_key(opt))
                                            };
                                            let bg = opt.map(|s| s.accent_hex()).unwrap_or("#94a3b8");
                                            view! {
                                                <button
                                                    type="button"
                                                    class="btn btn-sm color-btn"
                                                    style=format!("background: {bg}; color: #111;")
                                                    data-testid=test_id
                                                    on:click=move |_| {
                                                        if is_ww {
                                                            state.send_game_action(&WizardAction::WerewolfSwap { suit: opt });
                                                        } else {
                                                            state.send_game_action(&WizardAction::ChooseTrump { suit: opt });
                                                        }
                                                    }
                                                >{suit_opt_label(opt)}</button>
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>
                            }
                        })}

                        {(phase == WizardPhase::Bidding && !is_spectator && (is_my_turn || (view.rules.hidden_bidding && current_bid.is_none()))).then(|| view! {
                            <div class="sub-picker-panel" data-testid="wizard-bid-panel">
                                <div class="sub-picker-head">
                                    <span>"Place Your Bid"</span>
                                    {forbidden_bid.map(|fb| view! {
                                        <span class="sum-badge badge-bad" data-testid="wizard-forbidden-bid">{format!("Cannot bid {fb}")}</span>
                                    })}
                                </div>
                                <div class="target-picker-row">
                                    {(0..=round_num).map(|b| {
                                        let is_forbidden = forbidden_bid == Some(b);
                                        let test_id = format!("wizard-bid-opt-{b}");
                                        view! {
                                            <button
                                                type="button"
                                                class=if is_forbidden { "btn btn-ghost btn-sm" } else { "btn btn-primary btn-sm" }
                                                data-testid=test_id
                                                disabled=is_forbidden
                                                on:click=move |_| {
                                                    state.play_cue(SfxCue::ButtonTap);
                                                    state.send_game_action(&WizardAction::PlaceBid { bid: b });
                                                }
                                            >{b.to_string()}</button>
                                        }
                                    }).collect_view()}
                                </div>
                                <button
                                    type="button"
                                    class="btn btn-secondary btn-sm action-full"
                                    data-testid="wizard-bid-btn"
                                    disabled=true
                                >"Tap a number above to lock bid"</button>
                            </div>
                        })}

                        {(phase == WizardPhase::CloudAdjust && is_my_turn).then(|| view! {
                            <div class="sub-picker-panel" data-testid="wizard-cloud-panel">
                                <div class="sub-picker-head"><span>"Cloud Trick! Adjust your bid:"</span></div>
                                <div class="target-picker-row">
                                    {cloud_deltas.into_iter().map(|d| {
                                        let lbl = if d > 0 { format!("+{d}") } else { d.to_string() };
                                        let test_id = format!("wizard-cloud-delta-{d}");
                                        view! {
                                            <button
                                                type="button"
                                                class="btn btn-primary btn-md"
                                                data-testid=test_id
                                                on:click=move |_| state.send_game_action(&WizardAction::CloudAdjust { delta: d })
                                            >{lbl}</button>
                                        }
                                    }).collect_view()}
                                </div>
                            </div>
                        })}

                        {(!is_spectator).then(|| view! {
                            <div class="my-hand-panel">
                                <div class="stage-prompt-bar">
                                    <span class="stage-prompt-text">
                                        {if juggler_needed {
                                            "JUGGLER: Tap 1 card to pass left"
                                        } else if phase == WizardPhase::Playing && is_my_turn {
                                            "Play a highlighted legal card"
                                        } else {
                                            "Your hand"
                                        }}
                                    </span>
                                    <span class="my-score-chip">{format!("{} card{}", hand.len(), if hand.len() == 1 { "" } else { "s" })}</span>
                                </div>

                                {move || selected_idx.get().and_then(|idx| {
                                    let card = hand_for_check.get(idx).copied()?;
                                    let is_shape = matches!(card, WizardCard::Shapeshifter);
                                    let needs_suit = matches!(
                                        card,
                                        WizardCard::Shapeshifter
                                            | WizardCard::Juggler
                                            | WizardCard::Cloud
                                            | WizardCard::Dragon
                                    );
                                    if !(phase == WizardPhase::Playing && is_my_turn && needs_suit) {
                                        return None;
                                    }
                                    Some(view! {
                                        <div class="sub-picker-panel">
                                            {is_shape.then(|| view! {
                                                <div class="target-picker-row">
                                                    <span class="field-label">"Play Shapeshifter as:"</span>
                                                    <button
                                                        type="button"
                                                        class=move || if shapeshifter_choice.get() == ShapeshifterChoice::Wizard { "btn btn-primary btn-xs" } else { "btn btn-ghost btn-xs" }
                                                        data-testid="wizard-shapeshifter-wizard"
                                                        on:click=move |_| shapeshifter_choice.set(ShapeshifterChoice::Wizard)
                                                    >"Wizard"</button>
                                                    <button
                                                        type="button"
                                                        class=move || if shapeshifter_choice.get() == ShapeshifterChoice::Jester { "btn btn-primary btn-xs" } else { "btn btn-ghost btn-xs" }
                                                        data-testid="wizard-shapeshifter-jester"
                                                        on:click=move |_| shapeshifter_choice.set(ShapeshifterChoice::Jester)
                                                    >"Jester"</button>
                                                </div>
                                            })}
                                            <div class="target-picker-row">
                                                <span class="field-label">"Declare suit (if leading):"</span>
                                                {WizardSuit::ALL.into_iter().map(|suit| {
                                                    let test_id = format!("wizard-declare-suit-{}", suit.as_str());
                                                    let active = move || declared_suit.get() == Some(suit);
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class=move || if active() { "btn btn-sm color-btn selected" } else { "btn btn-sm color-btn" }
                                                            style=format!("background: {}; color: #111;", suit.accent_hex())
                                                            data-testid=test_id
                                                            on:click=move |_| declared_suit.set(Some(suit))
                                                        >{suit.label()}</button>
                                                    }
                                                }).collect_view()}
                                            </div>
                                        </div>
                                    })
                                })}

                                <div class="hand-fan-grid">
                                    {hand.into_iter().enumerate().map(|(idx, card)| {
                                        let is_legal = (phase == WizardPhase::Playing && is_my_turn && legal.contains(&idx))
                                            || juggler_needed;
                                        let test_id = if juggler_needed {
                                            format!("wizard-juggler-pass-{idx}")
                                        } else {
                                            format!("wizard-hand-card-{idx}")
                                        };
                                        let cls = move || {
                                            let mut s = "card-slot-btn".to_owned();
                                            if is_legal { s.push_str(" selectable"); }
                                            if selected_idx.get() == Some(idx) { s.push_str(" selected"); }
                                            s
                                        };
                                        view! {
                                            <button
                                                type="button"
                                                class=cls
                                                data-testid=test_id
                                                disabled=!is_legal
                                                on:click=move |_| {
                                                    state.play_cue(SfxCue::ButtonTap);
                                                    state.send_presence(platform_core::PlayerPresence {
                                                        activity: platform_core::PresenceActivity::HoldingCard,
                                                        focused_card_index: Some(idx),
                                                        ..Default::default()
                                                    });
                                                    if juggler_needed {
                                                        state.send_game_action(&WizardAction::JugglerPass { card_index: idx });
                                                    } else if matches!(
                                                        card,
                                                        WizardCard::Shapeshifter
                                                            | WizardCard::Juggler
                                                            | WizardCard::Cloud
                                                    ) {
                                                        selected_idx.set(Some(idx));
                                                    } else {
                                                        selected_idx.set(None);
                                                        state.send_game_action(&WizardAction::PlayCard {
                                                            card_index: idx,
                                                            declared_suit: None,
                                                            shapeshifter_as: None,
                                                        });
                                                    }
                                                }
                                            >
                                                <ModCard
                                                    card_key=card.card_key()
                                                    label=card.label()
                                                    sublabel=card.sublabel()
                                                    accent_hex=Some(card.accent_hex().to_owned())
                                                    size_class="card-sm"
                                                />
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>

                                {(phase == WizardPhase::Playing && is_my_turn).then(|| view! {
                                    <button
                                        type="button"
                                        class="btn btn-primary btn-md action-full"
                                        data-testid="wizard-play-btn"
                                        disabled=move || selected_idx.get().is_none()
                                        on:click=move |_| {
                                            if let Some(idx) = selected_idx.get_untracked() {
                                                let card = hand_for_play.get(idx).copied();
                                                let ss = if matches!(card, Some(WizardCard::Shapeshifter)) {
                                                    Some(shapeshifter_choice.get_untracked())
                                                } else {
                                                    None
                                                };
                                                let ds = declared_suit.get_untracked();
                                                selected_idx.set(None);
                                                declared_suit.set(None);
                                                state.send_game_action(&WizardAction::PlayCard {
                                                    card_index: idx,
                                                    declared_suit: ds,
                                                    shapeshifter_as: ss,
                                                });
                                            }
                                        }
                                    >"Play Selected Card"</button>
                                })}
                            </div>
                        })}
                    </div>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn WizardTvStage(view: WizardTvView) -> impl IntoView {
    let active_name = lookup_name(
        view.players.iter().map(|p| (&p.id, p.name.as_str())),
        &view.active_player_id,
    );
    let trump_label = suit_opt_label(view.trump_suit);
    let status = match view.phase {
        WizardPhase::Bidding => format!("BIDDING · Trump: {trump_label}"),
        WizardPhase::Playing => format!("{active_name}'s turn · Trump: {trump_label}"),
        WizardPhase::RoundEnd => format!("ROUND {} COMPLETE", view.round_number),
        WizardPhase::GameOver => "WIZARD CHAMPION!".to_owned(),
        _ => format!("Trump: {trump_label}"),
    };
    let winners = view.winner_ids.clone();

    view! {
        <section class="tv-stage" data-testid="tv-wizard-stage">
            <GameTvTopBar
                game_id=game_wizard::GAME_ID
                default_title="Wizard"
                round_label=format!("R{}/{}", view.round_number, view.total_rounds)
                status_text=status
            />
            <EventTicker />

            <div class="tv-arena-grid">
                <div class="tv-table-main">
                    <div class="tv-center-piles">
                        {view.trump_card.map(|tc| view! {
                            <div class="tv-pile">
                                <ModCard
                                    card_key=tc.card_key()
                                    label=tc.label()
                                    sublabel=Some(trump_label.to_owned())
                                    accent_hex=Some(tc.accent_hex().to_owned())
                                    size_class="card-tv-sm"
                                />
                                <span class="tv-pile-label">{format!("TRUMP: {trump_label}")}</span>
                            </div>
                        })}
                        <div class="wizard-trick-row">
                            {view.current_trick.into_iter().map(|pc| view! {
                                <div class="tv-pile">
                                    <ModCard
                                        card_key=pc.card.card_key()
                                        label=pc.card.label()
                                        sublabel=pc.card.sublabel()
                                        accent_hex=Some(pc.card.accent_hex().to_owned())
                                        size_class="card-tv-sm"
                                    />
                                    <span class="tv-pile-label">{pc.player_name}</span>
                                </div>
                            }).collect_view()}
                        </div>
                    </div>

                    <div class="tv-seats-grid">
                        {view.players.iter().map(|p| {
                            let is_active = p.id == view.active_player_id && view.phase == WizardPhase::Playing;
                            let bid_txt = match p.current_bid {
                                Some(b) => format!("{}/{}", p.tricks_won, b),
                                None if p.bid_locked => format!("{}/?", p.tricks_won),
                                None => format!("{}/—", p.tricks_won),
                            };
                            let cls = if is_active { "tv-seat active-spotlight" } else { "tv-seat" };
                            view! {
                                <div class=cls>
                                    <div class="tv-seat-head">
                                        <AvatarChip avatar=p.avatar size_class="avatar-md" />
                                        <div class="tv-seat-meta">
                                            <div class="tv-seat-name">
                                                {p.name.clone()}
                                                {p.is_dealer.then(|| view! { <span class="sum-badge badge-neutral">"DEALER"</span> })}
                                            </div>
                                            <div class="tv-seat-score">{format!("Tricks {bid_txt} · {} pts", p.total_score)}</div>
                                        </div>
                                    </div>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                </div>

                <aside class="tv-scoreboard-side panel-card">
                    <div class="tv-section-label">"SCOREBOARD"</div>
                    <div class="scoreboard-list">
                        {view.players.into_iter().enumerate().map(|(i, p)| {
                            let is_win = winners.contains(&p.id);
                            view! {
                                <SimpleScoreRow
                                    rank_label=if is_win { "★".to_owned() } else { format!("#{}", i + 1) }
                                    avatar=p.avatar
                                    name=p.name
                                    is_bot=p.is_bot
                                    score_text=format!("{} pts", p.total_score)
                                    is_winner=is_win
                                />
                            }
                        }).collect_view()}
                    </div>
                </aside>
            </div>
        </section>
    }
}
