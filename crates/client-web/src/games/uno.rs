use crate::components::{AvatarChip, EventTicker, ModCard, RoundControlsFooter};
use crate::games::{GamePhoneHeader, GameTvTopBar, SimpleScoreRow, SpectatorBanner, lookup_name};
use crate::state::AppState;
use game_uno::{UnoAction, UnoCardKind, UnoCardView, UnoColor, UnoPhase, UnoPlayerView, UnoTvView};
use leptos::prelude::*;
use platform_core::{PlayerId, SfxCue};

fn card_sublabel(card: &UnoCardView) -> Option<String> {
    match (card.color, card.kind) {
        (Some(c), _) => Some(c.display_name().to_uppercase()),
        (None, UnoCardKind::Wild) => Some("WILD".to_owned()),
        (None, UnoCardKind::WildDrawFour) => Some("WILD +4".to_owned()),
        _ => None,
    }
}

pub fn render_phone(state: AppState, view_json: serde_json::Value) -> AnyView {
    let Ok(v) = serde_json::from_value::<UnoPlayerView>(view_json) else {
        return view! { <div class="panel-card loading-panel">"Loading UNO…"</div> }.into_any();
    };
    view! { <UnoPhoneView state=state view=v /> }.into_any()
}

pub fn render_tv(_state: AppState, view_json: serde_json::Value) -> AnyView {
    let Ok(v) = serde_json::from_value::<UnoTvView>(view_json) else {
        return view! { <div class="tv-boot-card">"Loading UNO Stage…"</div> }.into_any();
    };
    view! { <UnoTvStage view=v /> }.into_any()
}

#[component]
fn UnoPhoneView(state: AppState, view: UnoPlayerView) -> impl IntoView {
    let pending_card_idx = RwSignal::new(Option::<usize>::None);
    let pending_color = RwSignal::new(Option::<UnoColor>::None);
    let call_uno_with_play = RwSignal::new(false);

    let is_spectator = state.is_spectator();
    let is_host = state.is_host();
    let my_id = state.player_id.get();
    let is_my_turn = !is_spectator
        && my_id.as_ref() == Some(&view.active_player_id)
        && view.phase == UnoPhase::Playing;

    let active_name = lookup_name(
        view.players.iter().map(|p| (&p.id, p.name.as_str())),
        &view.active_player_id,
    );
    let turn_label = match view.phase {
        UnoPhase::Playing => {
            if is_my_turn {
                "YOUR TURN".to_owned()
            } else {
                format!("{active_name}'s turn")
            }
        }
        UnoPhase::RoundEnd => "ROUND OVER".to_owned(),
        UnoPhase::GameOver => "GAME OVER".to_owned(),
    };

    let active_color_label = view
        .active_color
        .map(|c| c.display_name().to_uppercase())
        .unwrap_or_else(|| "ANY".to_owned());
    let active_hex = view.active_color_hex.clone();
    let dir_arrow = view.direction.arrow_label().to_owned();
    let seven_zero = view.rules.seven_zero_swap;
    let hand_for_pending = view.viewer_hand.clone();
    let opponents_for_swap: Vec<(PlayerId, String)> = view
        .players
        .iter()
        .filter(|p| my_id.as_ref() != Some(&p.id))
        .map(|p| (p.id.clone(), p.name.clone()))
        .collect();

    view! {
        <section class="table-screen game-uno" data-testid="game-stage-uno">
            <GamePhoneHeader
                game_id=game_uno::GAME_ID
                default_title="UNO"
                round_label=format!("R{}", view.round_number)
                turn_label=turn_label
                is_my_turn=is_my_turn
            />

            {is_spectator.then(|| view! { <SpectatorBanner /> })}

            {if matches!(view.phase, UnoPhase::RoundEnd | UnoPhase::GameOver) {
                let is_over = view.phase == UnoPhase::GameOver;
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
                                        view! {
                                            <div class=cls>
                                                <div class="summary-player-top">
                                                    <span class="summary-player-name">
                                                        {res.name}
                                                        {res.is_winner.then(|| view! { <span class="badge-crown">"WIN"</span> })}
                                                    </span>
                                                    <div class="summary-scores">
                                                        <span class="sum-delta">{format!("+{}", res.round_delta)}</span>
                                                        <span class="sum-total">{format!("Total {}", res.new_total)}</span>
                                                    </div>
                                                </div>
                                                <div class="summary-hand">
                                                    {res.remaining_cards.into_iter().map(|c| {
                                                        let sub = card_sublabel(&c);
                                                        view! {
                                                            <ModCard
                                                                card_key=c.card_key
                                                                label=c.label
                                                                sublabel=sub
                                                                accent_hex=Some(c.accent_hex)
                                                                size_class="card-xs"
                                                            />
                                                        }
                                                    }).collect_view()}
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
                let pending_draw = view.pending_draw;
                let can_pass = view.can_pass_after_draw;
                let can_call_uno = view.can_call_uno && !is_spectator;
                let hand_len = view.viewer_hand.len();
                let catchable = view.catchable_player_ids.clone();
                let playable = view.playable_indices.clone();
                let jump_in = view.jump_in_indices.clone();

                view! {
                    <div class="table-play-flow">
                        <div class="status-ribbon-row">
                            <span class="pill-chip">{dir_arrow}</span>
                            <span class="pill-chip" style=format!("border-color: {active_hex}; color: {active_hex};")>
                                {format!("COLOR: {active_color_label}")}
                            </span>
                            {(pending_draw > 0).then(|| view! {
                                <span class="pill-chip pill-danger">{format!("STACK +{pending_draw}")}</span>
                            })}
                        </div>

                        <div class="opponents-strip">
                            {view.players.iter().filter(|p| my_id.as_ref() != Some(&p.id)).map(|opp| {
                                let is_active = opp.id == view.active_player_id;
                                let is_catchable = catchable.contains(&opp.id) && !is_spectator;
                                let catch_id = opp.id.clone();
                                let catch_test = format!("uno-catch-{}", opp.id.as_str());
                                let cls = if is_active { "opp-panel active-turn" } else { "opp-panel" };
                                view! {
                                    <div class=cls>
                                        <div class="opp-head">
                                            <AvatarChip avatar=opp.avatar size_class="avatar-xs" />
                                            <span class="opp-name">
                                                {opp.name.clone()}
                                                {opp.is_bot.then(|| view! { <span class="badge-bot-sm">"BOT"</span> })}
                                                {opp.called_uno.then(|| view! { <span class="badge-cabo">"UNO!"</span> })}
                                            </span>
                                            <span class="opp-score">{format!("{}c · {}p", opp.hand_count, opp.total_score)}</span>
                                        </div>
                                        {is_catchable.then(|| view! {
                                            <button
                                                type="button"
                                                class="btn btn-cabo btn-xs action-full"
                                                data-testid=catch_test
                                                on:click=move |_| state.send_game_action(&UnoAction::CatchUno {
                                                    target_player: catch_id.clone(),
                                                })
                                            >"CATCH UNO (+2)"</button>
                                        })}
                                    </div>
                                }
                            }).collect_view()}
                        </div>

                        <div class="center-table">
                            <button
                                type="button"
                                class=if is_my_turn { "pile-btn action-glow" } else { "pile-btn" }
                                data-testid="uno-draw-btn"
                                disabled=!is_my_turn
                                on:click=move |_| {
                                    pending_card_idx.set(None);
                                    pending_color.set(None);
                                    state.send_game_action(&UnoAction::DrawCard);
                                }
                            >
                                <ModCard
                                    card_key="back".to_owned()
                                    label="DECK".to_owned()
                                    size_class="card-sm"
                                    face_down=true
                                />
                                <span class="pile-label">
                                    {if pending_draw > 0 { format!("DRAW +{pending_draw}") } else { format!("DECK ({})", view.deck_count) }}
                                </span>
                            </button>

                            <div class="pile-btn">
                                {match view.discard_top {
                                    Some(top) => {
                                        let sub = card_sublabel(&top);
                                        view! {
                                            <ModCard
                                                card_key=top.card_key
                                                label=top.label
                                                sublabel=sub
                                                accent_hex=Some(top.accent_hex)
                                                size_class="card-sm"
                                            />
                                        }.into_any()
                                    }
                                    None => view! { <div class="empty-pile">"—"</div> }.into_any(),
                                }}
                                <span class="pile-label">"TOP"</span>
                            </div>
                        </div>

                        <EventTicker />

                        {if is_spectator {
                            view! { <div class="panel-card action-idle-note">"Spectating live UNO match."</div> }.into_any()
                        } else {
                            view! {
                                <div class="my-hand-panel">
                                    <div class="stage-prompt-bar">
                                        <span class="stage-prompt-text">
                                            {if is_my_turn {
                                                if pending_draw > 0 { "Stack matching draw card or draw penalty" } else { "Play a highlighted card or Draw" }
                                            } else if !jump_in.is_empty() {
                                                "JUMP-IN available!"
                                            } else {
                                                "Waiting for your turn…"
                                            }}
                                        </span>
                                        <span class="my-score-chip">{format!("{hand_len} cards")}</span>
                                    </div>

                                    <div class="action-grid-2">
                                        {can_call_uno.then(|| view! {
                                            <button
                                                type="button"
                                                class="btn btn-cabo btn-md"
                                                data-testid="uno-call-btn"
                                                on:click=move |_| state.send_game_action(&UnoAction::CallUno)
                                            >"CALL UNO!"</button>
                                        })}
                                        {(is_my_turn && can_pass).then(|| view! {
                                            <button
                                                type="button"
                                                class="btn btn-secondary btn-md"
                                                data-testid="uno-pass-after-draw-btn"
                                                on:click=move |_| {
                                                    pending_card_idx.set(None);
                                                    state.send_game_action(&UnoAction::PassAfterDraw);
                                                }
                                            >"Keep & Pass"</button>
                                        })}
                                    </div>

                                    {{
                                        let opps_pending = opponents_for_swap.clone();
                                        move || pending_card_idx.get().and_then(|idx| {
                                            let card = hand_for_pending.get(idx)?.clone();
                                            let needs_color = card.kind.is_wild();
                                            let needs_swap = seven_zero && matches!(card.kind, UnoCardKind::Number(7)) && !opps_pending.is_empty();
                                            let opps = opps_pending.clone();
                                        Some(view! {
                                            <div class="sub-picker-panel" data-testid="uno-card-options">
                                                <div class="sub-picker-head">
                                                    <span>{format!("Playing {}", card.label)}</span>
                                                    <button
                                                        type="button"
                                                        class="chip-btn"
                                                        on:click=move |_| {
                                                            pending_card_idx.set(None);
                                                            pending_color.set(None);
                                                        }
                                                    >"Cancel"</button>
                                                </div>

                                                {(hand_len == 2).then(|| view! {
                                                    <button
                                                        type="button"
                                                        class=move || if call_uno_with_play.get() { "chip-btn chip-active" } else { "chip-btn" }
                                                        on:click=move |_| call_uno_with_play.update(|v| *v = !*v)
                                                    >{move || if call_uno_with_play.get() { "✓ Call UNO with play" } else { "Call UNO with play?" }}</button>
                                                })}

                                                {needs_color.then(|| view! {
                                                    <div class="color-picker-grid">
                                                        {UnoColor::ALL.into_iter().map(|col| {
                                                            let test_id = format!("uno-color-{}", col.as_str());
                                                            let style = format!("background: {}; color: #111;", col.accent_hex());
                                                            let active = move || pending_color.get() == Some(col);
                                                            view! {
                                                                <button
                                                                    type="button"
                                                                    class=move || if active() { "btn btn-sm color-btn selected" } else { "btn btn-sm color-btn" }
                                                                    style=style
                                                                    data-testid=test_id
                                                                    on:click=move |_| {
                                                                        if needs_swap {
                                                                            pending_color.set(Some(col));
                                                                        } else {
                                                                            let call_uno = call_uno_with_play.get_untracked() || hand_len == 2;
                                                                            pending_card_idx.set(None);
                                                                            pending_color.set(None);
                                                                            call_uno_with_play.set(false);
                                                                            state.send_game_action(&UnoAction::PlayCard {
                                                                                card_index: idx,
                                                                                chosen_color: Some(col),
                                                                                swap_target: None,
                                                                                call_uno,
                                                                            });
                                                                        }
                                                                    }
                                                                >{col.display_name()}</button>
                                                            }
                                                        }).collect_view()}
                                                    </div>
                                                })}

                                                {needs_swap.then(|| view! {
                                                    <div class="target-picker-row">
                                                        <span class="field-label">"Swap hand with:"</span>
                                                        {opps.into_iter().map(|(oid, oname)| {
                                                            let test_id = format!("uno-swap-target-{}", oid.as_str());
                                                            let oid_send = oid.clone();
                                                            view! {
                                                                <button
                                                                    type="button"
                                                                    class="btn btn-secondary btn-sm"
                                                                    data-testid=test_id
                                                                    on:click=move |_| {
                                                                        let col = pending_color.get_untracked();
                                                                        let call_uno = call_uno_with_play.get_untracked();
                                                                        pending_card_idx.set(None);
                                                                        pending_color.set(None);
                                                                        call_uno_with_play.set(false);
                                                                        state.send_game_action(&UnoAction::PlayCard {
                                                                            card_index: idx,
                                                                            chosen_color: col,
                                                                            swap_target: Some(oid_send.clone()),
                                                                            call_uno,
                                                                        });
                                                                    }
                                                                >{oname}</button>
                                                            }
                                                        }).collect_view()}
                                                    </div>
                                                })}
                                            </div>
                                        })
                                    })}}

                                    <div class="hand-fan-grid">
                                        {view.viewer_hand.into_iter().enumerate().map(|(idx, card)| {
                                            let can_play = is_my_turn && playable.contains(&idx);
                                            let can_jump = !is_my_turn && jump_in.contains(&idx);
                                            let is_wild = card.kind.is_wild();
                                            let is_seven_swap = seven_zero && matches!(card.kind, UnoCardKind::Number(7)) && !opponents_for_swap.is_empty();
                                            let sub = card_sublabel(&card);
                                            let test_id = format!("uno-hand-card-{idx}");
                                            let jump_test_id = format!("uno-jump-in-{idx}");
                                            let cls = move || {
                                                let mut s = "card-slot-btn".to_owned();
                                                if can_play || can_jump { s.push_str(" selectable"); }
                                                if pending_card_idx.get() == Some(idx) { s.push_str(" selected"); }
                                                s
                                            };
                                            view! {
                                                <div class="uno-card-wrap">
                                                    <button
                                                        type="button"
                                                        class=cls
                                                        data-testid=test_id
                                                        disabled=!(can_play || can_jump)
                                                        on:pointerenter=move |_| {
                                                            if can_play || can_jump {
                                                                state.send_presence(platform_core::PlayerPresence {
                                                                    activity: platform_core::PresenceActivity::BrowsingHand,
                                                                    focused_card_index: Some(idx),
                                                                    ..Default::default()
                                                                });
                                                            }
                                                        }
                                                        on:click=move |_| {
                                                            state.play_cue(SfxCue::ButtonTap);
                                                            if can_jump {
                                                                state.send_game_action(&UnoAction::JumpIn { card_index: idx });
                                                            } else if is_wild || is_seven_swap {
                                                                state.send_presence(platform_core::PlayerPresence {
                                                                    activity: platform_core::PresenceActivity::HoldingCard,
                                                                    focused_card_index: Some(idx),
                                                                    ..Default::default()
                                                                });
                                                                pending_card_idx.set(Some(idx));
                                                                pending_color.set(None);
                                                            } else {
                                                                let call_uno = call_uno_with_play.get_untracked();
                                                                call_uno_with_play.set(false);
                                                                pending_card_idx.set(None);
                                                                state.send_game_action(&UnoAction::PlayCard {
                                                                    card_index: idx,
                                                                    chosen_color: None,
                                                                    swap_target: None,
                                                                    call_uno,
                                                                });
                                                            }
                                                        }
                                                    >
                                                        <ModCard
                                                            card_key=card.card_key
                                                            label=card.label
                                                            sublabel=sub
                                                            accent_hex=Some(card.accent_hex)
                                                            size_class="card-sm"
                                                            badge=if can_jump { Some("JUMP".to_owned()) } else { None }
                                                        />
                                                    </button>
                                                    {can_jump.then(|| view! {
                                                        <button
                                                            type="button"
                                                            class="btn btn-cabo btn-xs"
                                                            data-testid=jump_test_id
                                                            on:click=move |_| state.send_game_action(&UnoAction::JumpIn { card_index: idx })
                                                        >"JUMP IN"</button>
                                                    })}
                                                </div>
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>
                            }.into_any()
                        }}
                    </div>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn UnoTvStage(view: UnoTvView) -> impl IntoView {
    let active_name = lookup_name(
        view.players.iter().map(|p| (&p.id, p.name.as_str())),
        &view.active_player_id,
    );
    let active_color = view
        .active_color
        .map(|c| c.display_name().to_uppercase())
        .unwrap_or_else(|| "ANY".to_owned());
    let status = match view.phase {
        UnoPhase::Playing => format!("{active_name}'s turn · {active_color}"),
        UnoPhase::RoundEnd => format!("ROUND {} COMPLETE", view.round_number),
        UnoPhase::GameOver => "UNO CHAMPION!".to_owned(),
    };
    let winners = view.winner_ids.clone();

    view! {
        <section class="tv-stage" data-testid="tv-uno-stage">
            <GameTvTopBar
                game_id=game_uno::GAME_ID
                default_title="UNO"
                round_label=format!("ROUND {}", view.round_number)
                status_text=status
            />
            <EventTicker />

            <div class="tv-arena-grid">
                <div class="tv-table-main">
                    <div class="tv-center-piles">
                        <div class="tv-pile">
                            <ModCard card_key="back".to_owned() label="DECK".to_owned() size_class="card-tv" face_down=true />
                            <span class="tv-pile-label">{format!("DECK · {}", view.deck_count)}</span>
                        </div>
                        <div class="tv-pile">
                            {match view.discard_top {
                                Some(top) => {
                                    let sub = card_sublabel(&top);
                                    view! { <ModCard card_key=top.card_key label=top.label sublabel=sub accent_hex=Some(top.accent_hex) size_class="card-tv" /> }.into_any()
                                }
                                None => view! { <div class="empty-pile empty-pile-tv">"—"</div> }.into_any(),
                            }}
                            <span class="tv-pile-label" style=format!("color: {};", view.active_color_hex)>
                                {format!("COLOR: {active_color} · {}", view.direction.arrow_label())}
                            </span>
                        </div>
                        {(view.pending_draw > 0).then(|| view! {
                            <div class="tv-pile">
                                <span class="pill-chip pill-danger">{format!("PENDING +{}", view.pending_draw)}</span>
                            </div>
                        })}
                    </div>

                    <div class="tv-seats-grid">
                        {view.players.iter().map(|p| {
                            let is_active = p.id == view.active_player_id && view.phase == UnoPhase::Playing;
                            let cls = if is_active { "tv-seat active-spotlight" } else { "tv-seat" };
                            view! {
                                <div class=cls>
                                    <div class="tv-seat-head">
                                        <AvatarChip avatar=p.avatar size_class="avatar-md" />
                                        <div class="tv-seat-meta">
                                            <div class="tv-seat-name">
                                                {p.name.clone()}
                                                {p.is_bot.then(|| view! { <span class="badge-bot">"BOT"</span> })}
                                                {p.called_uno.then(|| view! { <span class="badge-cabo">"UNO!"</span> })}
                                            </div>
                                            <div class="tv-seat-score">{format!("{} cards · {} pts", p.hand_count, p.total_score)}</div>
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
                                    badge=if p.called_uno { Some("UNO".to_owned()) } else { None }
                                />
                            }
                        }).collect_view()}
                    </div>
                </aside>
            </div>
        </section>
    }
}
