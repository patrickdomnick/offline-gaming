use crate::components::{AvatarChip, EventTicker, ModCard, RoundControlsFooter};
use crate::games::{GamePhoneHeader, GameTvTopBar, SimpleScoreRow, SpectatorBanner, lookup_name};
use crate::state::AppState;
use game_nope::{
    NopeAction, NopeCard, NopeCardKind, NopeColor, NopePhase, NopePlayerView, NopeTvView,
};
use leptos::prelude::*;
use platform_core::{PlayerId, SfxCue};

fn nope_card_meta(card: &NopeCard) -> (String, Option<String>, String) {
    match card.kind {
        NopeCardKind::Single { color, count } => (
            count.to_string(),
            Some(color.upper_label().to_owned()),
            color.accent_hex().to_owned(),
        ),
        NopeCardKind::Dual {
            color_a,
            color_b,
            count,
        } => (
            count.to_string(),
            Some(format!(
                "{} / {}",
                color_a.upper_label(),
                color_b.upper_label()
            )),
            color_a.accent_hex().to_owned(),
        ),
        NopeCardKind::Reset => (
            "RESET".to_owned(),
            Some("CLEAR REQ".to_owned()),
            "#845ef7".to_owned(),
        ),
        NopeCardKind::Invisible { color } => (
            "INVIS".to_owned(),
            Some(color.upper_label().to_owned()),
            color.accent_hex().to_owned(),
        ),
        NopeCardKind::Nominate => (
            "NOMINATE".to_owned(),
            Some("TARGET".to_owned()),
            "#ff4791".to_owned(),
        ),
    }
}

pub fn render_phone(state: AppState, view_json: serde_json::Value) -> AnyView {
    let Ok(v) = serde_json::from_value::<NopePlayerView>(view_json) else {
        return view! { <div class="panel-card loading-panel">"Loading NOPE!…"</div> }.into_any();
    };
    view! { <NopePhoneView state=state view=v /> }.into_any()
}

pub fn render_tv(_state: AppState, view_json: serde_json::Value) -> AnyView {
    let Ok(v) = serde_json::from_value::<NopeTvView>(view_json) else {
        return view! { <div class="tv-boot-card">"Loading NOPE! Stage…"</div> }.into_any();
    };
    view! { <NopeTvStage view=v /> }.into_any()
}

#[component]
fn NopePhoneView(state: AppState, view: NopePlayerView) -> impl IntoView {
    let selected = RwSignal::new(Vec::<usize>::new());
    let nom_target = RwSignal::new(Option::<PlayerId>::None);
    let nom_color = RwSignal::new(NopeColor::Red);
    let nom_count = RwSignal::new(1u8);

    let is_spectator = state.is_spectator();
    let is_host = state.is_host();
    let my_id = state.player_id.get();
    let is_my_turn = !is_spectator
        && my_id.as_ref() == Some(&view.active_player_id)
        && view.phase == NopePhase::Playing;

    let active_name = lookup_name(
        view.players.iter().map(|p| (&p.id, p.name.as_str())),
        &view.active_player_id,
    );
    let turn_label = match view.phase {
        NopePhase::Playing => {
            if is_my_turn {
                "YOUR TURN".to_owned()
            } else {
                format!("{active_name}'s turn")
            }
        }
        NopePhase::RoundEnd => "ROUND OVER".to_owned(),
        NopePhase::GameOver => "GAME OVER".to_owned(),
    };

    let hand_clone = view.viewer_hand.clone();
    let nominate_targets: Vec<(PlayerId, String)> = view
        .players
        .iter()
        .filter(|p| !p.eliminated && my_id.as_ref() != Some(&p.id))
        .map(|p| (p.id.clone(), p.name.clone()))
        .collect();

    view! {
        <section class="table-screen game-nope" data-testid="game-stage-nope">
            <GamePhoneHeader
                game_id=game_nope::GAME_ID
                default_title="NOPE!"
                round_label=format!("R{}", view.round_number)
                turn_label=turn_label
                is_my_turn=is_my_turn
            />
            {is_spectator.then(|| view! { <SpectatorBanner /> })}

            {if matches!(view.phase, NopePhase::RoundEnd | NopePhase::GameOver) {
                let is_over = view.phase == NopePhase::GameOver;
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
                                    {sum.standings.into_iter().map(|st| {
                                        let cls = if st.is_round_winner || st.is_match_winner {
                                            "summary-player-row highlight"
                                        } else {
                                            "summary-player-row"
                                        };
                                        view! {
                                            <div class=cls>
                                                <div class="summary-player-top">
                                                    <span class="summary-player-name">
                                                        {st.name}
                                                        {st.eliminated.then(|| view! { <span class="sum-badge badge-bad">"OUT"</span> })}
                                                        {st.is_round_winner.then(|| view! { <span class="badge-crown">"WIN"</span> })}
                                                    </span>
                                                    <div class="summary-scores">
                                                        <span class="sum-delta">{format!("{} cards left", st.cards_remaining)}</span>
                                                        <span class="sum-total">{format!("Wins: {}", st.round_wins)}</span>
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
                                            score_text=format!("{} wins", p.round_wins)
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
                let req_badge = view.requirement.badge_text.clone();
                let draw_pen = view.draw_penalty_count;
                let has_selected_nominate = move || {
                    let sel = selected.get();
                    sel.len() == 1
                        && hand_clone
                            .get(sel[0])
                            .is_some_and(|c| matches!(c.kind, NopeCardKind::Nominate))
                };
                let hand_for_action = view.viewer_hand.clone();
                let hand_for_btn = view.viewer_hand.clone();
                let can_play_set = view.can_play_set;
                let can_play_action = view.can_play_action;
                let must_draw = view.must_draw;
                let can_say_nope = view.can_say_nope;

                view! {
                    <div class="table-play-flow">
                        <div class="requirement-banner" data-testid="nope-requirement-badge">
                            {req_badge}
                        </div>

                        <div class="opponents-strip">
                            {view.players.iter().filter(|p| my_id.as_ref() != Some(&p.id)).map(|opp| {
                                let cls = if opp.is_active { "opp-panel active-turn" } else { "opp-panel" };
                                view! {
                                    <div class=cls>
                                        <div class="opp-head">
                                            <AvatarChip avatar=opp.avatar size_class="avatar-xs" />
                                            <span class="opp-name">
                                                {opp.name.clone()}
                                                {opp.is_bot.then(|| view! { <span class="badge-bot-sm">"BOT"</span> })}
                                                {opp.eliminated.then(|| view! { <span class="sum-badge badge-bad">"OUT"</span> })}
                                            </span>
                                            <span class="opp-score">{format!("{}c · {}W", opp.hand_count, opp.round_wins)}</span>
                                        </div>
                                    </div>
                                }
                            }).collect_view()}
                        </div>

                        <div class="center-table">
                            <div class="pile-btn">
                                <ModCard card_key="back".to_owned() label="DECK".to_owned() size_class="card-sm" face_down=true />
                                <span class="pile-label">{format!("DECK ({})", view.deck_count)}</span>
                            </div>
                            <div class="pile-btn">
                                {match view.discard_top {
                                    Some(top) => {
                                        let (lbl, sub, hex) = nope_card_meta(&top);
                                        view! {
                                            <ModCard card_key=top.card_key label=lbl sublabel=sub accent_hex=Some(hex) size_class="card-sm" />
                                        }.into_any()
                                    }
                                    None => view! { <div class="empty-pile">"—"</div> }.into_any(),
                                }}
                                <span class="pile-label">"TOP"</span>
                            </div>
                            {view.underlying_card.map(|und| {
                                let (lbl, sub, hex) = nope_card_meta(&und);
                                view! {
                                    <div class="pile-btn">
                                        <ModCard card_key=und.card_key label=lbl sublabel=sub accent_hex=Some(hex) size_class="card-xs" />
                                        <span class="pile-label">"UNDER"</span>
                                    </div>
                                }
                            })}
                        </div>

                        <EventTicker />

                        {(!is_spectator).then(|| view! {
                            <div class="my-hand-panel">
                                <div class="stage-prompt-bar">
                                    <span class="stage-prompt-text">
                                        {if is_my_turn {
                                            "Select card(s) to play, Draw, or say NOPE!"
                                        } else {
                                            "Waiting for your turn…"
                                        }}
                                    </span>
                                    <span class="my-score-chip">{format!("{} cards", view.viewer_hand.len())}</span>
                                </div>

                                {move || has_selected_nominate().then(|| {
                                    let targets = nominate_targets.clone();
                                    view! {
                                        <div class="sub-picker-panel" data-testid="nope-nominate-picker">
                                            <div class="field-label">"Nominate Player"</div>
                                            <div class="target-picker-row">
                                                {targets.into_iter().map(|(tid, tname)| {
                                                    let tid_chk = tid.clone();
                                                    let test_id = format!("nope-nom-target-{}", tid.as_str());
                                                    let active = move || nom_target.get().as_ref() == Some(&tid_chk);
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class=move || if active() { "btn btn-cabo btn-xs" } else { "btn btn-secondary btn-xs" }
                                                            data-testid=test_id
                                                            on:click=move |_| nom_target.set(Some(tid.clone()))
                                                        >{tname}</button>
                                                    }
                                                }).collect_view()}
                                            </div>
                                            <div class="field-label">"Color & Count"</div>
                                            <div class="color-picker-grid">
                                                {NopeColor::ALL.into_iter().map(|col| {
                                                    let test_id = format!("nope-nom-color-{}", col.as_str());
                                                    let active = move || nom_color.get() == col;
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class=move || if active() { "btn btn-sm color-btn selected" } else { "btn btn-sm color-btn" }
                                                            style=format!("background: {}; color: #111;", col.accent_hex())
                                                            data-testid=test_id
                                                            on:click=move |_| nom_color.set(col)
                                                        >{col.upper_label()}</button>
                                                    }
                                                }).collect_view()}
                                            </div>
                                            <div class="target-picker-row">
                                                {[1u8, 2, 3].into_iter().map(|n| {
                                                    let test_id = format!("nope-nom-count-{n}");
                                                    let active = move || nom_count.get() == n;
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class=move || if active() { "btn btn-primary btn-xs" } else { "btn btn-ghost btn-xs" }
                                                            data-testid=test_id
                                                            on:click=move |_| nom_count.set(n)
                                                        >{format!("×{n}")}</button>
                                                    }
                                                }).collect_view()}
                                            </div>
                                        </div>
                                    }
                                })}

                                <div class="hand-fan-grid">
                                    {view.viewer_hand.into_iter().enumerate().map(|(idx, card)| {
                                        let (lbl, sub, hex) = nope_card_meta(&card);
                                        let test_id = format!("nope-hand-card-{idx}");
                                        let is_sel = move || selected.get().contains(&idx);
                                        let cls = move || {
                                            let mut s = "card-slot-btn".to_owned();
                                            if is_my_turn { s.push_str(" selectable"); }
                                            if is_sel() { s.push_str(" selected"); }
                                            s
                                        };
                                        view! {
                                            <button
                                                type="button"
                                                class=cls
                                                data-testid=test_id
                                                disabled=!is_my_turn
                                                on:click=move |_| {
                                                    state.play_cue(SfxCue::ButtonTap);
                                                    state.send_presence(platform_core::PlayerPresence {
                                                        activity: platform_core::PresenceActivity::HoldingCard,
                                                        focused_card_index: Some(idx),
                                                        ..Default::default()
                                                    });
                                                    selected.update(|list| {
                                                        if let Some(pos) = list.iter().position(|&i| i == idx) {
                                                            list.remove(pos);
                                                        } else {
                                                            list.push(idx);
                                                        }
                                                    });
                                                }
                                            >
                                                <ModCard
                                                    card_key=card.card_key
                                                    label=lbl
                                                    sublabel=sub
                                                    accent_hex=Some(hex)
                                                    size_class="card-sm"
                                                />
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>

                                <div class="action-grid-2">
                                    <button
                                        type="button"
                                        class="btn btn-primary btn-md"
                                        data-testid="nope-play-set-btn"
                                        disabled=move || !is_my_turn || !can_play_set || selected.get().is_empty()
                                        on:click=move |_| {
                                            let indices = selected.get_untracked();
                                            if !indices.is_empty() {
                                                selected.set(Vec::new());
                                                state.send_game_action(&NopeAction::PlaySet { card_indices: indices });
                                            }
                                        }
                                    >{move || format!("Play Set ({})", selected.get().len())}</button>

                                    <button
                                        type="button"
                                        class="btn btn-secondary btn-md"
                                        data-testid="nope-play-action-btn"
                                        disabled=move || {
                                            let sel = selected.get();
                                            !is_my_turn
                                                || !can_play_action
                                                || sel.len() != 1
                                                || !hand_for_btn.get(sel[0]).is_some_and(NopeCard::is_action)
                                        }
                                        on:click=move |_| {
                                            let sel = selected.get_untracked();
                                            if let Some(&idx) = sel.first() {
                                                let is_nom = hand_for_action
                                                    .get(idx)
                                                    .is_some_and(|c| matches!(c.kind, NopeCardKind::Nominate));
                                                let (nt, nc, nk) = if is_nom {
                                                    (nom_target.get_untracked(), Some(nom_color.get_untracked()), Some(nom_count.get_untracked()))
                                                } else {
                                                    (None, None, None)
                                                };
                                                selected.set(Vec::new());
                                                state.send_game_action(&NopeAction::PlayAction {
                                                    card_index: idx,
                                                    nominate_target: nt,
                                                    nominate_color: nc,
                                                    nominate_count: nk,
                                                });
                                            }
                                        }
                                    >"Play Action"</button>
                                </div>

                                <div class="action-grid-2">
                                    <button
                                        type="button"
                                        class="btn btn-secondary btn-md"
                                        data-testid="nope-draw-btn"
                                        disabled=!(is_my_turn && must_draw)
                                        on:click=move |_| {
                                            selected.set(Vec::new());
                                            state.send_game_action(&NopeAction::DrawCard);
                                        }
                                    >{format!("Draw (+{draw_pen})")}</button>
                                    <button
                                        type="button"
                                        class="btn btn-cabo btn-md"
                                        data-testid="nope-say-nope-btn"
                                        disabled=!(is_my_turn && can_say_nope)
                                        on:click=move |_| {
                                            selected.set(Vec::new());
                                            state.send_game_action(&NopeAction::SayNope);
                                        }
                                    >"NOPE!"</button>
                                </div>
                            </div>
                        })}
                    </div>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn NopeTvStage(view: NopeTvView) -> impl IntoView {
    let active_name = lookup_name(
        view.players.iter().map(|p| (&p.id, p.name.as_str())),
        &view.active_player_id,
    );
    let status = match view.phase {
        NopePhase::Playing => format!("{active_name}'s turn · {}", view.requirement.badge_text),
        NopePhase::RoundEnd => format!("ROUND {} COMPLETE", view.round_number),
        NopePhase::GameOver => "NOPE! CHAMPION!".to_owned(),
    };
    let winners = view.winner_ids.clone();

    view! {
        <section class="tv-stage" data-testid="tv-nope-stage">
            <GameTvTopBar
                game_id=game_nope::GAME_ID
                default_title="NOPE!"
                round_label=format!("ROUND {}", view.round_number)
                status_text=status
            />
            <EventTicker />

            <div class="requirement-banner">{view.requirement.badge_text}</div>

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
                                    let (lbl, sub, hex) = nope_card_meta(&top);
                                    view! { <ModCard card_key=top.card_key label=lbl sublabel=sub accent_hex=Some(hex) size_class="card-tv" /> }.into_any()
                                }
                                None => view! { <div class="empty-pile empty-pile-tv">"—"</div> }.into_any(),
                            }}
                            <span class="tv-pile-label">"TOP CARD"</span>
                        </div>
                        {view.underlying_card.map(|und| {
                            let (lbl, sub, hex) = nope_card_meta(&und);
                            view! {
                                <div class="tv-pile">
                                    <ModCard card_key=und.card_key label=lbl sublabel=sub accent_hex=Some(hex) size_class="card-tv-sm" />
                                    <span class="tv-pile-label">"UNDERNEATH"</span>
                                </div>
                            }
                        })}
                    </div>

                    <div class="tv-seats-grid">
                        {view.players.iter().map(|p| {
                            let cls = if p.is_active { "tv-seat active-spotlight" } else { "tv-seat" };
                            view! {
                                <div class=cls>
                                    <div class="tv-seat-head">
                                        <AvatarChip avatar=p.avatar size_class="avatar-md" />
                                        <div class="tv-seat-meta">
                                            <div class="tv-seat-name">
                                                {p.name.clone()}
                                                {p.eliminated.then(|| view! { <span class="sum-badge badge-bad">"OUT"</span> })}
                                            </div>
                                            <div class="tv-seat-score">{format!("{} cards · {} wins", p.hand_count, p.round_wins)}</div>
                                        </div>
                                    </div>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                </div>

                <aside class="tv-scoreboard-side panel-card">
                    <div class="tv-section-label">"STANDINGS"</div>
                    <div class="scoreboard-list">
                        {view.players.into_iter().enumerate().map(|(i, p)| {
                            let is_win = winners.contains(&p.id);
                            view! {
                                <SimpleScoreRow
                                    rank_label=if is_win { "★".to_owned() } else { format!("#{}", i + 1) }
                                    avatar=p.avatar
                                    name=p.name
                                    is_bot=p.is_bot
                                    score_text=format!("{} wins", p.round_wins)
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
