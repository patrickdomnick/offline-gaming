use crate::components::{AvatarChip, EventTicker, ModCard, RoundControlsFooter};
use crate::games::{GamePhoneHeader, GameTvTopBar, SimpleScoreRow, SpectatorBanner, lookup_name};
use crate::state::AppState;
use game_flip7_vengeance::{
    PendingPromptKind, PlayerRoundStatus, VengeanceAction, VengeancePhase, VengeancePlayerView,
    VengeanceTvView,
};
use leptos::prelude::*;
use platform_core::{PlayerId, SfxCue};

fn status_label(status: PlayerRoundStatus) -> Option<&'static str> {
    match status {
        PlayerRoundStatus::Active => None,
        PlayerRoundStatus::Stayed => Some("STAYED"),
        PlayerRoundStatus::Busted => Some("BUST"),
        PlayerRoundStatus::Flip7 => Some("FLIP 7!"),
    }
}

pub fn render_phone(state: AppState, view_json: serde_json::Value) -> AnyView {
    let Ok(v) = serde_json::from_value::<VengeancePlayerView>(view_json) else {
        return view! { <div class="panel-card loading-panel">"Loading Vengeance…"</div> }
            .into_any();
    };
    view! { <VengeancePhoneView state=state view=v /> }.into_any()
}

pub fn render_tv(_state: AppState, view_json: serde_json::Value) -> AnyView {
    let Ok(v) = serde_json::from_value::<VengeanceTvView>(view_json) else {
        return view! { <div class="tv-boot-card">"Loading Vengeance Stage…"</div> }.into_any();
    };
    view! { <VengeanceTvStage view=v /> }.into_any()
}

#[component]
fn VengeancePhoneView(state: AppState, view: VengeancePlayerView) -> impl IntoView {
    let swap_first = RwSignal::new(Option::<(PlayerId, usize)>::None);
    let swap_second = RwSignal::new(Option::<(PlayerId, usize)>::None);

    let is_spectator = state.is_spectator();
    let is_host = state.is_host();
    let my_id = state.player_id.get();
    let actor_is_me = view
        .pending_prompt
        .as_ref()
        .is_some_and(|pr| my_id.as_ref() == Some(&pr.actor_id));
    let is_my_turn = !is_spectator
        && view.phase == VengeancePhase::Playing
        && (view.can_hit || view.can_stay || actor_is_me);

    let active_name = lookup_name(
        view.players.iter().map(|p| (&p.id, p.name.as_str())),
        &view.active_player_id,
    );
    let turn_label = match view.phase {
        VengeancePhase::Playing => {
            if is_my_turn {
                "YOUR TURN".to_owned()
            } else {
                format!("{active_name}'s turn")
            }
        }
        VengeancePhase::RoundEnd => "ROUND OVER".to_owned(),
        VengeancePhase::GameOver => "GAME OVER".to_owned(),
    };

    view! {
        <section class="table-screen game-f7v" data-testid="game-stage-flip7-vengeance">
            <GamePhoneHeader
                game_id=game_flip7_vengeance::GAME_ID
                default_title="Flip 7 Vengeance"
                round_label=format!("R{}", view.round_number)
                turn_label=turn_label
                is_my_turn=is_my_turn
            />
            {is_spectator.then(|| view! { <SpectatorBanner /> })}

            {if matches!(view.phase, VengeancePhase::RoundEnd | VengeancePhase::GameOver) {
                let is_over = view.phase == VengeancePhase::GameOver;
                let winners = view.winner_ids.clone();
                view! {
                    <div class="summary-overlay-flow">
                        <div class="summary-card" data-testid="round-summary">
                            <div class="summary-header">
                                <span class="summary-eyebrow">{if is_over { "MATCH COMPLETE" } else { "ROUND COMPLETE" }}</span>
                                <h2 class="summary-title">{format!("Round {} Summary", view.round_number)}</h2>
                            </div>
                            {view.last_round_summary.map(|sum| view! {
                                <div class="summary-rows">
                                    {sum.player_results.into_iter().map(|res| {
                                        let cls = if res.is_round_winner { "summary-player-row highlight" } else { "summary-player-row" };
                                        let delta_str = if res.round_delta >= 0 { format!("+{}", res.round_delta) } else { res.round_delta.to_string() };
                                        view! {
                                            <div class=cls>
                                                <div class="summary-player-top">
                                                    <span class="summary-player-name">
                                                        {res.name}
                                                        {res.zero_locked.then(|| view! { <span class="sum-badge badge-neutral">"ZERO"</span> })}
                                                        {res.is_round_winner.then(|| view! { <span class="badge-crown">"WIN"</span> })}
                                                    </span>
                                                    <div class="summary-scores">
                                                        <span class="sum-delta">{delta_str}</span>
                                                        <span class="sum-total">{format!("Total {}", res.new_total)}</span>
                                                    </div>
                                                </div>
                                                <div class="summary-hand">
                                                    {res.cards.into_iter().map(|c| {
                                                        view! { <ModCard card_key=c.card_key label=c.label sublabel=c.sublabel accent_hex=Some(c.accent_hex) size_class="card-xs" /> }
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
                let prompt_opt = view.pending_prompt.clone();
                let player_names: Vec<(PlayerId, String)> = view
                    .players
                    .iter()
                    .map(|p| (p.id.clone(), p.name.clone()))
                    .collect();

                view! {
                    <div class="table-play-flow">
                        <div class="status-ribbon-row">
                            <span class="pill-chip">{format!("DECK: {}", view.deck_count)}</span>
                            {(view.forced_draw_remaining > 0).then(|| view! {
                                <span class="pill-chip pill-danger">{format!("FORCED DRAWS: {}", view.forced_draw_remaining)}</span>
                            })}
                        </div>

                        <EventTicker />

                        {prompt_opt.filter(|_| actor_is_me && !is_spectator).map(|pr| {
                            let kind = pr.kind;
                            let pnames = player_names.clone();
                            view! {
                                <div class="sub-picker-panel" data-testid="f7v-prompt-panel">
                                    <div class="sub-picker-head">
                                        <span>{pr.title}</span>
                                    </div>
                                    <p class="muted-text">{pr.description}</p>

                                    {match kind {
                                        PendingPromptKind::AssignModifier => {
                                            let targets: Vec<_> = pr.valid_players.into_iter().map(|pid| {
                                                let n = lookup_name(pnames.iter().map(|(i, s)| (i, s.as_str())), &pid);
                                                (pid, n)
                                            }).collect();
                                            view! {
                                                <div class="target-picker-row">
                                                    {targets.into_iter().map(|(tid, tname)| {
                                                        let test_id = format!("f7v-target-{}", tid.as_str());
                                                        view! {
                                                            <button
                                                                type="button"
                                                                class="btn btn-primary btn-sm"
                                                                data-testid=test_id
                                                                on:click=move |_| state.send_game_action(&VengeanceAction::AssignModifier {
                                                                    target_player: tid.clone(),
                                                                })
                                                            >{tname}</button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            }.into_any()
                                        }
                                        PendingPromptKind::AssignActionTarget => {
                                            let targets: Vec<_> = pr.valid_players.into_iter().map(|pid| {
                                                let n = lookup_name(pnames.iter().map(|(i, s)| (i, s.as_str())), &pid);
                                                (pid, n)
                                            }).collect();
                                            view! {
                                                <div class="target-picker-row">
                                                    {targets.into_iter().map(|(tid, tname)| {
                                                        let test_id = format!("f7v-target-{}", tid.as_str());
                                                        view! {
                                                            <button
                                                                type="button"
                                                                class="btn btn-primary btn-sm"
                                                                data-testid=test_id
                                                                on:click=move |_| state.send_game_action(&VengeanceAction::AssignActionTarget {
                                                                    target_player: tid.clone(),
                                                                })
                                                            >{tname}</button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            }.into_any()
                                        }
                                        PendingPromptKind::SwapCards => {
                                            let targets = pr.valid_card_targets;
                                            let pnames_swap = pnames.clone();
                                            view! {
                                                <div class="swap-picker-wrap">
                                                    <div class="target-picker-row">
                                                        {targets.into_iter().map(|ct| {
                                                            let owner = lookup_name(pnames_swap.iter().map(|(i, s)| (i, s.as_str())), &ct.player_id);
                                                            let pid = ct.player_id.clone();
                                                            let cidx = ct.card_idx;
                                                            let pid_chk = pid.clone();
                                                            let test_id = format!("f7v-card-target-{}-{cidx}", pid.as_str());
                                                            let is_sel = move || {
                                                                swap_first.get().as_ref() == Some(&(pid_chk.clone(), cidx))
                                                                    || swap_second.get().as_ref() == Some(&(pid_chk.clone(), cidx))
                                                            };
                                                            view! {
                                                                <button
                                                                    type="button"
                                                                    class=move || if is_sel() { "btn btn-cabo btn-xs" } else { "btn btn-secondary btn-xs" }
                                                                    data-testid=test_id
                                                                    on:click=move |_| {
                                                                        let choice = (pid.clone(), cidx);
                                                                        if swap_first.get_untracked().is_none() {
                                                                            swap_first.set(Some(choice));
                                                                        } else if swap_first.get_untracked().as_ref() == Some(&choice) {
                                                                            swap_first.set(None);
                                                                        } else if swap_second.get_untracked().as_ref() == Some(&choice) {
                                                                            swap_second.set(None);
                                                                        } else {
                                                                            swap_second.set(Some(choice));
                                                                        }
                                                                    }
                                                                >{format!("{owner}: {}", ct.card.label)}</button>
                                                            }
                                                        }).collect_view()}
                                                    </div>
                                                    <button
                                                        type="button"
                                                        class="btn btn-primary btn-md action-full"
                                                        data-testid="f7v-confirm-swap-btn"
                                                        disabled=move || swap_first.get().is_none() || swap_second.get().is_none()
                                                        on:click=move |_| {
                                                            if let (Some((pa, ca)), Some((pb, cb))) = (swap_first.get_untracked(), swap_second.get_untracked()) {
                                                                swap_first.set(None);
                                                                swap_second.set(None);
                                                                state.send_game_action(&VengeanceAction::ResolveSwap {
                                                                    player_a: pa,
                                                                    card_a_idx: ca,
                                                                    player_b: pb,
                                                                    card_b_idx: cb,
                                                                });
                                                            }
                                                        }
                                                    >"Confirm Swap (2 Cards)"</button>
                                                </div>
                                            }.into_any()
                                        }
                                        PendingPromptKind::StealCard => {
                                            let targets = pr.valid_card_targets;
                                            let pnames_steal = pnames.clone();
                                            view! {
                                                <div class="target-picker-row">
                                                    {targets.into_iter().map(|ct| {
                                                        let owner = lookup_name(pnames_steal.iter().map(|(i, s)| (i, s.as_str())), &ct.player_id);
                                                        let test_id = format!("f7v-card-target-{}-{}", ct.player_id.as_str(), ct.card_idx);
                                                        view! {
                                                            <button
                                                                type="button"
                                                                class="btn btn-primary btn-xs"
                                                                data-testid=test_id
                                                                on:click=move |_| state.send_game_action(&VengeanceAction::ResolveSteal {
                                                                    target_player: ct.player_id.clone(),
                                                                    card_idx: ct.card_idx,
                                                                })
                                                            >{format!("Steal {owner}: {}", ct.card.label)}</button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            }.into_any()
                                        }
                                        PendingPromptKind::DiscardCard => {
                                            let targets = pr.valid_card_targets;
                                            let pnames_dis = pnames.clone();
                                            view! {
                                                <div class="target-picker-row">
                                                    {targets.into_iter().map(|ct| {
                                                        let owner = lookup_name(pnames_dis.iter().map(|(i, s)| (i, s.as_str())), &ct.player_id);
                                                        let test_id = format!("f7v-card-target-{}-{}", ct.player_id.as_str(), ct.card_idx);
                                                        view! {
                                                            <button
                                                                type="button"
                                                                class="btn btn-cabo btn-xs"
                                                                data-testid=test_id
                                                                on:click=move |_| state.send_game_action(&VengeanceAction::ResolveDiscard {
                                                                    target_player: ct.player_id.clone(),
                                                                    card_idx: ct.card_idx,
                                                                })
                                                            >{format!("Trash {owner}: {}", ct.card.label)}</button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            }.into_any()
                                        }
                                        PendingPromptKind::Flip7Bonus => {
                                            let bonus = pr.bonus_amount.unwrap_or(15);
                                            let targets: Vec<_> = pr.valid_players.into_iter().map(|pid| {
                                                let n = lookup_name(pnames.iter().map(|(i, s)| (i, s.as_str())), &pid);
                                                (pid, n)
                                            }).collect();
                                            view! {
                                                <div class="target-picker-row">
                                                    <button
                                                        type="button"
                                                        class="btn btn-primary btn-sm"
                                                        data-testid="f7v-bonus-keep-btn"
                                                        on:click=move |_| state.send_game_action(&VengeanceAction::ResolveFlip7Bonus {
                                                            subtract_target: None,
                                                        })
                                                    >{format!("Add +{bonus} to Me")}</button>
                                                    {targets.into_iter().map(|(tid, tname)| {
                                                        let test_id = format!("f7v-bonus-sub-{}", tid.as_str());
                                                        view! {
                                                            <button
                                                                type="button"
                                                                class="btn btn-cabo btn-sm"
                                                                data-testid=test_id
                                                                on:click=move |_| state.send_game_action(&VengeanceAction::ResolveFlip7Bonus {
                                                                    subtract_target: Some(tid.clone()),
                                                                })
                                                            >{format!("Subtract -{bonus} from {tname}")}</button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            }.into_any()
                                        }
                                    }}
                                </div>
                            }
                        })}

                        {(!is_spectator).then(|| view! {
                            <div class="action-grid-2">
                                <button
                                    type="button"
                                    class="btn btn-primary btn-lg"
                                    data-testid="f7v-hit-btn"
                                    disabled=!view.can_hit
                                    on:click=move |_| {
                                        state.play_cue(SfxCue::ButtonTap);
                                        state.send_game_action(&VengeanceAction::Hit);
                                    }
                                >"HIT (DRAW)"</button>
                                <button
                                    type="button"
                                    class="btn btn-secondary btn-lg"
                                    data-testid="f7v-stay-btn"
                                    disabled=!view.can_stay
                                    on:click=move |_| {
                                        state.play_cue(SfxCue::ButtonTap);
                                        state.send_game_action(&VengeanceAction::Stay);
                                    }
                                >"STAY"</button>
                            </div>
                        })}

                        <div class="flip7-seats-stack">
                            {view.players.into_iter().map(|p| {
                                let is_me = my_id.as_ref() == Some(&p.id);
                                let is_active = p.id == view.active_player_id;
                                let b = status_label(p.status);
                                let cls = if is_active {
                                    "panel-card flip7-seat active-turn"
                                } else {
                                    "panel-card flip7-seat"
                                };
                                let proj = if p.projected_round_score >= 0 {
                                    format!("+{}", p.projected_round_score)
                                } else {
                                    p.projected_round_score.to_string()
                                };
                                view! {
                                    <div class=cls>
                                        <div class="opp-head">
                                            <AvatarChip avatar=p.avatar size_class="avatar-xs" />
                                            <span class="opp-name">
                                                {p.name}
                                                {is_me.then(|| view! { <span class="badge-you">"YOU"</span> })}
                                                {p.must_hit.then(|| view! { <span class="badge-cabo">"MUST HIT"</span> })}
                                                {p.holds_special_zero.then(|| view! { <span class="sum-badge badge-neutral">"0-LOCK"</span> })}
                                                {p.holds_unlucky_7.then(|| view! { <span class="sum-badge badge-bad">"7!"</span> })}
                                                {p.holds_lucky_13.then(|| view! { <span class="sum-badge badge-good">"13★"</span> })}
                                                {b.map(|lbl| view! { <span class="badge-cabo">{lbl}</span> })}
                                            </span>
                                            <span class="opp-score">{format!("Now {proj} · Tot {}", p.total_score)}</span>
                                        </div>
                                        <div class="flip7-card-row">
                                            {p.cards.into_iter().map(|c| {
                                                view! { <ModCard card_key=c.card_key label=c.label sublabel=c.sublabel accent_hex=Some(c.accent_hex) size_class="card-xs" /> }
                                            }).collect_view()}
                                            <span class="flip7-count-chip">{format!("{}/7", p.unique_number_count)}</span>
                                        </div>
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                    </div>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn VengeanceTvStage(view: VengeanceTvView) -> impl IntoView {
    let active_name = lookup_name(
        view.players.iter().map(|p| (&p.id, p.name.as_str())),
        &view.active_player_id,
    );
    let status = match view.phase {
        VengeancePhase::Playing => format!("{active_name}'s turn · Deck {}", view.deck_count),
        VengeancePhase::RoundEnd => format!("ROUND {} COMPLETE", view.round_number),
        VengeancePhase::GameOver => "VENGEANCE CHAMPION!".to_owned(),
    };
    let winners = view.winner_ids.clone();

    view! {
        <section class="tv-stage" data-testid="tv-flip7-vengeance-stage">
            <GameTvTopBar
                game_id=game_flip7_vengeance::GAME_ID
                default_title="Flip 7 Vengeance"
                round_label=format!("ROUND {}", view.round_number)
                status_text=status
            />
            <EventTicker />

            <div class="tv-arena-grid">
                <div class="tv-seats-grid">
                    {view.players.iter().map(|p| {
                        let is_active = p.id == view.active_player_id && view.phase == VengeancePhase::Playing;
                        let cls = if is_active { "tv-seat active-spotlight" } else { "tv-seat" };
                        let b = status_label(p.status);
                        view! {
                            <div class=cls>
                                <div class="tv-seat-head">
                                    <AvatarChip avatar=p.avatar size_class="avatar-md" />
                                    <div class="tv-seat-meta">
                                        <div class="tv-seat-name">
                                            {p.name.clone()}
                                            {p.must_hit.then(|| view! { <span class="badge-cabo">"MUST HIT"</span> })}
                                            {b.map(|lbl| view! { <span class="badge-cabo">{lbl}</span> })}
                                        </div>
                                        <div class="tv-seat-score">{format!("Proj {} · Total {} · {}/7", p.projected_round_score, p.total_score, p.unique_number_count)}</div>
                                    </div>
                                </div>
                                <div class="tv-seat-cards">
                                    {p.cards.iter().cloned().map(|c| {
                                        view! { <ModCard card_key=c.card_key label=c.label sublabel=c.sublabel accent_hex=Some(c.accent_hex) size_class="card-tv-sm" /> }
                                    }).collect_view()}
                                </div>
                            </div>
                        }
                    }).collect_view()}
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
