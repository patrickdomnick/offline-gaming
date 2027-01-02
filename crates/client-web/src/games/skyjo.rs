use crate::components::{AvatarChip, EventTicker, ModCard, RoundControlsFooter};
use crate::games::{GamePhoneHeader, GameTvTopBar, SimpleScoreRow, SpectatorBanner, lookup_name};
use crate::state::AppState;
use game_skyjo::{
    SkyjoAction, SkyjoPhase, SkyjoPlayerView, SkyjoTvView, TurnStage, card_accent_hex, card_key,
};
use leptos::prelude::*;
use platform_core::SfxCue;

pub fn render_phone(state: AppState, view_json: serde_json::Value) -> AnyView {
    let Ok(v) = serde_json::from_value::<SkyjoPlayerView>(view_json) else {
        return view! { <div class="panel-card loading-panel">"Loading Skyjo…"</div> }.into_any();
    };
    view! { <SkyjoPhoneView state=state view=v /> }.into_any()
}

pub fn render_tv(_state: AppState, view_json: serde_json::Value) -> AnyView {
    let Ok(v) = serde_json::from_value::<SkyjoTvView>(view_json) else {
        return view! { <div class="tv-boot-card">"Loading Skyjo Stage…"</div> }.into_any();
    };
    view! { <SkyjoTvStage view=v /> }.into_any()
}

#[component]
fn SkyjoPhoneView(state: AppState, view: SkyjoPlayerView) -> impl IntoView {
    let selected_slot = RwSignal::new(Option::<usize>::None);
    let is_spectator = state.is_spectator();
    let is_host = state.is_host();
    let my_id = state.player_id.get();

    let is_my_turn = !is_spectator
        && view.phase == SkyjoPhase::Playing
        && my_id.as_ref() == view.active_player_id.as_ref();
    let is_initial = !is_spectator && view.phase == SkyjoPhase::InitialReveal;

    let active_name = view
        .active_player_id
        .as_ref()
        .map(|aid| lookup_name(view.players.iter().map(|p| (&p.id, p.name.as_str())), aid))
        .unwrap_or_default();

    let turn_label = match view.phase {
        SkyjoPhase::InitialReveal => format!("REVEAL {}", view.viewer_initial_reveals_remaining),
        SkyjoPhase::Playing => {
            if is_my_turn {
                "YOUR TURN".to_owned()
            } else {
                format!("{active_name}'s turn")
            }
        }
        SkyjoPhase::RoundEnd => "ROUND OVER".to_owned(),
        SkyjoPhase::GameOver => "GAME OVER".to_owned(),
    };

    let me = my_id
        .as_ref()
        .and_then(|id| view.players.iter().find(|p| &p.id == id).cloned());

    view! {
        <section class="table-screen game-skyjo" data-testid="game-stage-skyjo">
            <GamePhoneHeader
                game_id=game_skyjo::GAME_ID
                default_title="Skyjo"
                round_label=format!("R{}", view.round_number)
                turn_label=turn_label
                is_my_turn=is_my_turn
            />
            {is_spectator.then(|| view! { <SpectatorBanner /> })}

            {if matches!(view.phase, SkyjoPhase::RoundEnd | SkyjoPhase::GameOver) {
                let is_over = view.phase == SkyjoPhase::GameOver;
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
                                                        {res.doubled.then(|| view! { <span class="sum-badge badge-bad">"×2"</span> })}
                                                        {(res.columns_cleared > 0).then(|| view! { <span class="sum-badge badge-good">{format!("{} COL", res.columns_cleared)}</span> })}
                                                        {res.is_winner.then(|| view! { <span class="badge-crown">"LOW"</span> })}
                                                    </span>
                                                    <div class="summary-scores">
                                                        <span class="sum-delta">{format!("+{}", res.round_delta)}</span>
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
                            <h3 class="mini-head">"Standings (Lowest Wins)"</h3>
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
                let stage = view.turn_stage;
                let can_choose = is_my_turn && stage == TurnStage::ChooseAction;
                let can_decide_drawn = is_my_turn && stage == TurnStage::DecideDrawnCard;
                let can_place_discard = is_my_turn && stage == TurnStage::PlaceDiscardCard;
                let reveals_left = view.viewer_initial_reveals_remaining;

                view! {
                    <div class="table-play-flow">
                        {view.final_turns_left.map(|left| view! {
                            <div class="cabo-alert-banner">{format!("FINAL ROUND — {left} turn(s) remaining")}</div>
                        })}

                        <div class="center-table">
                            <button
                                type="button"
                                class=if can_choose { "pile-btn action-glow" } else { "pile-btn" }
                                data-testid="skyjo-draw-deck-btn"
                                disabled=!can_choose
                                on:click=move |_| {
                                    selected_slot.set(None);
                                    state.send_game_action(&SkyjoAction::DrawDeck);
                                }
                            >
                                <ModCard card_key="back".to_owned() label="DECK".to_owned() size_class="card-sm" face_down=true />
                                <span class="pile-label">{format!("DECK ({})", view.deck_count)}</span>
                            </button>

                            <button
                                type="button"
                                class=if can_choose && view.discard_top.is_some() { "pile-btn action-glow" } else { "pile-btn" }
                                data-testid="skyjo-take-discard-btn"
                                disabled=!(can_choose && view.discard_top.is_some())
                                on:click=move |_| {
                                    selected_slot.set(None);
                                    state.send_game_action(&SkyjoAction::TakeDiscard);
                                }
                            >
                                {match view.discard_top {
                                    Some(val) => view! {
                                        <ModCard
                                            card_key=card_key(val)
                                            label=val.to_string()
                                            accent_hex=Some(card_accent_hex(val).to_owned())
                                            size_class="card-sm"
                                        />
                                    }.into_any(),
                                    None => view! { <div class="empty-pile">"—"</div> }.into_any(),
                                }}
                                <span class="pile-label">"DISCARD"</span>
                            </button>
                        </div>

                        {view.drawn_card.map(|val| view! {
                            <div class="drawn-card-banner" data-testid="skyjo-drawn-banner">
                                <ModCard
                                    card_key=card_key(val)
                                    label=val.to_string()
                                    accent_hex=Some(card_accent_hex(val).to_owned())
                                    size_class="card-sm"
                                />
                                <div class="drawn-card-meta">
                                    <div class="drawn-card-kicker">
                                        {if view.drawn_from_discard { "TAKEN DISCARD (MUST SWAP)" } else { "DRAWN CARD" }}
                                    </div>
                                    <div class="drawn-card-title">{format!("Value {val}")}</div>
                                </div>
                            </div>
                        })}

                        <EventTicker />

                        {me.map(|my_table| view! {
                            <div class="my-hand-panel">
                                <div class="stage-prompt-bar">
                                    <span class="stage-prompt-text">
                                        {if is_initial {
                                            if reveals_left > 0 {
                                                format!("Tap {reveals_left} face-down card(s) to reveal")
                                            } else {
                                                "Waiting for others to reveal…".to_owned()
                                            }
                                        } else if can_choose {
                                            "Draw from Deck or take Discard".to_owned()
                                        } else if can_decide_drawn {
                                            "Tap a slot: Swap or Discard & Flip".to_owned()
                                        } else if can_place_discard {
                                            "Tap a slot to replace with Discard card".to_owned()
                                        } else {
                                            format!("Waiting on {active_name}…")
                                        }}
                                    </span>
                                    <span class="my-score-chip">
                                        {format!("Vis {} · Tot {}", my_table.visible_sum, my_table.total_score)}
                                    </span>
                                </div>

                                {(my_table.cleared_columns > 0).then(|| view! {
                                    <div class="pill-chip pill-good">{format!("{} column(s) cleared!", my_table.cleared_columns)}</div>
                                })}

                                <div class="skyjo-grid" data-testid="skyjo-own-grid">
                                    {my_table.cards.into_iter().enumerate().map(|(idx, slot)| {
                                        let test_id = format!("skyjo-grid-slot-{idx}");
                                        let can_tap = !slot.cleared
                                            && ((is_initial && reveals_left > 0 && !slot.face_up)
                                                || can_decide_drawn
                                                || can_place_discard);
                                        let is_sel = move || selected_slot.get() == Some(idx);
                                        let cls = move || {
                                            let mut s = "skyjo-slot-btn".to_owned();
                                            if slot.cleared { s.push_str(" cleared"); }
                                            if can_tap { s.push_str(" selectable"); }
                                            if is_sel() { s.push_str(" selected"); }
                                            s
                                        };
                                        view! {
                                            <button
                                                type="button"
                                                class=cls
                                                data-testid=test_id
                                                disabled=!can_tap
                                                on:click=move |_| {
                                                    state.play_cue(SfxCue::ButtonTap);
                                                    if is_initial && reveals_left > 0 && !slot.face_up {
                                                        state.send_game_action(&SkyjoAction::RevealInitial { slot_index: idx });
                                                    } else if can_place_discard {
                                                        selected_slot.set(None);
                                                        state.send_game_action(&SkyjoAction::SwapGrid { slot_index: idx });
                                                    } else if can_decide_drawn {
                                                        selected_slot.set(Some(idx));
                                                        state.send_presence(platform_core::PlayerPresence {
                                                            activity: platform_core::PresenceActivity::BrowsingHand,
                                                            focused_card_index: Some(idx),
                                                            ..Default::default()
                                                        });
                                                    }
                                                }
                                            >
                                                {if slot.cleared {
                                                    view! { <div class="skyjo-cleared-cell">"✓"</div> }.into_any()
                                                } else if let (true, Some(val)) = (slot.face_up, slot.value) {
                                                    view! {
                                                        <ModCard
                                                            card_key=card_key(val)
                                                            label=val.to_string()
                                                            accent_hex=Some(card_accent_hex(val).to_owned())
                                                            size_class="card-skyjo"
                                                        />
                                                    }.into_any()
                                                } else {
                                                    view! {
                                                        <ModCard
                                                            card_key="back".to_owned()
                                                            label="?".to_owned()
                                                            size_class="card-skyjo"
                                                            face_down=true
                                                        />
                                                    }.into_any()
                                                }}
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>

                                {can_decide_drawn.then(|| view! {
                                    <div class="action-grid-2">
                                        <button
                                            type="button"
                                            class="btn btn-primary btn-md"
                                            data-testid="skyjo-swap-btn"
                                            disabled=move || selected_slot.get().is_none()
                                            on:click=move |_| {
                                                if let Some(idx) = selected_slot.get_untracked() {
                                                    selected_slot.set(None);
                                                    state.send_game_action(&SkyjoAction::SwapGrid { slot_index: idx });
                                                }
                                            }
                                        >"Swap Selected"</button>
                                        <button
                                            type="button"
                                            class="btn btn-secondary btn-md"
                                            data-testid="skyjo-discard-flip-btn"
                                            disabled=move || selected_slot.get().is_none()
                                            on:click=move |_| {
                                                if let Some(idx) = selected_slot.get_untracked() {
                                                    selected_slot.set(None);
                                                    state.send_game_action(&SkyjoAction::DiscardAndFlip { slot_index: idx });
                                                }
                                            }
                                        >"Discard & Flip"</button>
                                    </div>
                                })}
                            </div>
                        })}

                        <details class="table-glance-drawer">
                            <summary>"Table Glance · Watch TV"</summary>
                            <div class="opponents-strip">
                                {view.players.into_iter().filter(|p| my_id.as_ref() != Some(&p.id)).map(|opp| {
                                    let is_active = view.active_player_id.as_ref() == Some(&opp.id);
                                    let cls = if is_active { "opp-panel active-turn" } else { "opp-panel" };
                                    view! {
                                        <div class=cls>
                                            <div class="opp-head">
                                                <AvatarChip avatar=opp.avatar size_class="avatar-xs" />
                                                <span class="opp-name">
                                                    {opp.name}
                                                    {(opp.cleared_columns > 0).then(|| view! { <span class="sum-badge badge-good">{format!("{}C", opp.cleared_columns)}</span> })}
                                                </span>
                                                <span class="opp-score">{format!("V{} · T{}", opp.visible_sum, opp.total_score)}</span>
                                            </div>
                                            <div class="skyjo-grid skyjo-grid-mini">
                                                {opp.cards.into_iter().map(|slot| {
                                                    if slot.cleared {
                                                        view! { <div class="skyjo-mini-cell cleared">"✓"</div> }.into_any()
                                                    } else if let (true, Some(val)) = (slot.face_up, slot.value) {
                                                        view! { <div class="skyjo-mini-cell" style=format!("background: {}; color: #111;", card_accent_hex(val))>{val}</div> }.into_any()
                                                    } else {
                                                        view! { <div class="skyjo-mini-cell hidden">"·"</div> }.into_any()
                                                    }
                                                }).collect_view()}
                                            </div>
                                        </div>
                                    }
                                }).collect_view()}
                            </div>
                        </details>
                    </div>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn SkyjoTvStage(view: SkyjoTvView) -> impl IntoView {
    let active_name = view
        .active_player_id
        .as_ref()
        .map(|aid| lookup_name(view.players.iter().map(|p| (&p.id, p.name.as_str())), aid))
        .unwrap_or_default();
    let status = match view.phase {
        SkyjoPhase::InitialReveal => "REVEAL 2 CARDS TO START".to_owned(),
        SkyjoPhase::Playing => format!("{active_name}'s turn"),
        SkyjoPhase::RoundEnd => format!("ROUND {} COMPLETE", view.round_number),
        SkyjoPhase::GameOver => "SKYJO CHAMPION!".to_owned(),
    };
    let winners = view.winner_ids.clone();

    view! {
        <section class="tv-stage" data-testid="tv-skyjo-stage">
            <GameTvTopBar
                game_id=game_skyjo::GAME_ID
                default_title="Skyjo"
                round_label=format!("ROUND {}", view.round_number)
                status_text=status
            />
            <EventTicker />

            <div class="tv-arena-grid">
                <div class="tv-table-main">
                    <div class="tv-center-piles">
                        <div class="tv-pile">
                            <ModCard card_key="back".to_owned() label="DECK".to_owned() size_class="card-tv-sm" face_down=true />
                            <span class="tv-pile-label">{format!("DECK · {}", view.deck_count)}</span>
                        </div>
                        <div class="tv-pile">
                            {match view.discard_top {
                                Some(val) => view! {
                                    <ModCard card_key=card_key(val) label=val.to_string() accent_hex=Some(card_accent_hex(val).to_owned()) size_class="card-tv-sm" />
                                }.into_any(),
                                None => view! { <div class="empty-pile">"—"</div> }.into_any(),
                            }}
                            <span class="tv-pile-label">"DISCARD"</span>
                        </div>
                    </div>

                    <div class="tv-seats-grid">
                        {view.players.iter().map(|p| {
                            let is_active = view.active_player_id.as_ref() == Some(&p.id);
                            let cls = if is_active { "tv-seat active-spotlight" } else { "tv-seat" };
                            view! {
                                <div class=cls>
                                    <div class="tv-seat-head">
                                        <AvatarChip avatar=p.avatar size_class="avatar-md" />
                                        <div class="tv-seat-meta">
                                            <div class="tv-seat-name">
                                                {p.name.clone()}
                                                {(p.cleared_columns > 0).then(|| view! { <span class="sum-badge badge-good">{format!("{} COL", p.cleared_columns)}</span> })}
                                            </div>
                                            <div class="tv-seat-score">{format!("Visible {} · Total {}", p.visible_sum, p.total_score)}</div>
                                        </div>
                                    </div>
                                    <div class="skyjo-grid skyjo-grid-tv">
                                        {p.cards.iter().map(|slot| {
                                            if slot.cleared {
                                                view! { <div class="skyjo-mini-cell cleared">"✓"</div> }.into_any()
                                            } else if let (true, Some(val)) = (slot.face_up, slot.value) {
                                                view! {
                                                    <ModCard
                                                        card_key=card_key(val)
                                                        label=val.to_string()
                                                        accent_hex=Some(card_accent_hex(val).to_owned())
                                                        size_class="card-skyjo-tv"
                                                    />
                                                }.into_any()
                                            } else {
                                                view! { <ModCard card_key="back".to_owned() label="?".to_owned() size_class="card-skyjo-tv" face_down=true /> }.into_any()
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                </div>

                <aside class="tv-scoreboard-side panel-card">
                    <div class="tv-section-label">"SCOREBOARD (LOWEST)"</div>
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
