use crate::components::{AvatarChip, EventTicker, ModCard, RoundControlsFooter};
use crate::games::{GamePhoneHeader, GameTvTopBar, SimpleScoreRow, SpectatorBanner, lookup_name};
use crate::state::AppState;
use game_flip7::{Flip7Action, Flip7Phase, Flip7PlayerView, Flip7TvView, PlayerRoundStatus};
use leptos::prelude::*;
use platform_core::SfxCue;

fn status_badge_label(status: PlayerRoundStatus, frozen: bool) -> Option<&'static str> {
    if frozen {
        return Some("FROZEN");
    }
    match status {
        PlayerRoundStatus::Active => None,
        PlayerRoundStatus::Stayed => Some("STAYED"),
        PlayerRoundStatus::Busted => Some("BUST"),
        PlayerRoundStatus::FlipSeven => Some("FLIP 7!"),
    }
}

pub fn render_phone(state: AppState, view_json: serde_json::Value) -> AnyView {
    let Ok(v) = serde_json::from_value::<Flip7PlayerView>(view_json) else {
        return view! { <div class="panel-card loading-panel">"Loading Flip 7…"</div> }.into_any();
    };
    view! { <Flip7PhoneView state=state view=v /> }.into_any()
}

pub fn render_tv(_state: AppState, view_json: serde_json::Value) -> AnyView {
    let Ok(v) = serde_json::from_value::<Flip7TvView>(view_json) else {
        return view! { <div class="tv-boot-card">"Loading Flip 7 Stage…"</div> }.into_any();
    };
    view! { <Flip7TvStage view=v /> }.into_any()
}

#[component]
fn Flip7PhoneView(state: AppState, view: Flip7PlayerView) -> impl IntoView {
    let is_spectator = state.is_spectator();
    let is_host = state.is_host();
    let my_id = state.player_id.get();
    let is_my_turn = !is_spectator
        && (view.can_hit || view.can_stay || view.must_assign_target)
        && view.phase == Flip7Phase::Playing;
    let active_name = lookup_name(
        view.players.iter().map(|p| (&p.id, p.name.as_str())),
        &view.active_player_id,
    );
    let turn_label = match view.phase {
        Flip7Phase::Playing => {
            if is_my_turn {
                "YOUR TURN".to_owned()
            } else {
                format!("{active_name}'s turn")
            }
        }
        Flip7Phase::RoundEnd => "ROUND OVER".to_owned(),
        Flip7Phase::GameOver => "GAME OVER".to_owned(),
    };

    view! {
        <section class="table-screen game-flip7" data-testid="game-stage-flip7">
            <GamePhoneHeader
                game_id=game_flip7::GAME_ID
                default_title="Flip 7"
                round_label=format!("R{}", view.round_number)
                turn_label=turn_label
                is_my_turn=is_my_turn
            />
            {is_spectator.then(|| view! { <SpectatorBanner /> })}

            {if matches!(view.phase, Flip7Phase::RoundEnd | Flip7Phase::GameOver) {
                let is_over = view.phase == Flip7Phase::GameOver;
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
                                        let cls = if res.is_winner { "summary-player-row highlight" } else { "summary-player-row" };
                                        let b = status_badge_label(res.status, res.frozen);
                                        view! {
                                            <div class=cls>
                                                <div class="summary-player-top">
                                                    <span class="summary-player-name">
                                                        {res.name}
                                                        {b.map(|lbl| view! { <span class="sum-badge badge-neutral">{lbl}</span> })}
                                                        {res.is_winner.then(|| view! { <span class="badge-crown">"WIN"</span> })}
                                                    </span>
                                                    <div class="summary-scores">
                                                        <span class="sum-delta">{format!("+{}", res.round_score)}</span>
                                                        <span class="sum-total">{format!("Total {}", res.new_total)}</span>
                                                    </div>
                                                </div>
                                                <div class="summary-hand">
                                                    {res.cards.into_iter().map(|c| {
                                                        view! {
                                                            <ModCard
                                                                card_key=c.card_key
                                                                label=c.label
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
                let pending = view.pending_action.clone();
                let valid_targets = view.valid_target_ids.clone();
                view! {
                    <div class="table-play-flow">
                        <div class="status-ribbon-row">
                            <span class="pill-chip">{format!("DECK: {}", view.deck_count)}</span>
                            {(view.queued_action_count > 0).then(|| view! {
                                <span class="pill-chip pill-warn">{format!("QUEUED: {}", view.queued_action_count)}</span>
                            })}
                        </div>

                        <EventTicker />

                        {(view.must_assign_target && !is_spectator).then(|| pending.as_ref().map(|pa| {
                            let pa_label = pa.card.label.clone();
                            let target_players: Vec<_> = view
                                .players
                                .iter()
                                .filter(|p| valid_targets.contains(&p.id))
                                .cloned()
                                .collect();
                            view! {
                                <div class="sub-picker-panel" data-testid="flip7-target-picker">
                                    <div class="sub-picker-head">
                                        <span>{format!("Assign {pa_label} to:")}</span>
                                    </div>
                                    <div class="target-picker-row">
                                        {target_players.into_iter().map(|tp| {
                                            let tid = tp.id.clone();
                                            let tid_aim = tp.id.clone();
                                            let test_id = format!("flip7-target-{}", tp.id.as_str());
                                            view! {
                                                <button
                                                    type="button"
                                                    class="btn btn-primary btn-md"
                                                    data-testid=test_id
                                                    on:pointerenter=move |_| {
                                                        state.send_presence(platform_core::PlayerPresence {
                                                            activity: platform_core::PresenceActivity::AimingTarget,
                                                            aiming_player_id: Some(tid_aim.clone()),
                                                            ..Default::default()
                                                        });
                                                    }
                                                    on:click=move |_| {
                                                        state.play_cue(SfxCue::ButtonTap);
                                                        state.send_game_action(&Flip7Action::AssignActionTarget {
                                                            target_player: tid.clone(),
                                                        });
                                                    }
                                                >{tp.name}</button>
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>
                            }
                        }))}

                        {(!is_spectator).then(|| view! {
                            <div class="action-grid-2">
                                <button
                                    type="button"
                                    class="btn btn-primary btn-lg"
                                    data-testid="flip7-hit-btn"
                                    disabled=!view.can_hit
                                    on:click=move |_| {
                                        state.play_cue(SfxCue::ButtonTap);
                                        state.send_game_action(&Flip7Action::Hit);
                                    }
                                >"HIT (FLIP)"</button>
                                <button
                                    type="button"
                                    class="btn btn-secondary btn-lg"
                                    data-testid="flip7-stay-btn"
                                    disabled=!view.can_stay
                                    on:click=move |_| {
                                        state.play_cue(SfxCue::ButtonTap);
                                        state.send_game_action(&Flip7Action::Stay);
                                    }
                                >"STAY (BANK)"</button>
                            </div>
                        })}

                        <div class="flip7-seats-stack">
                            {view.players.into_iter().map(|p| {
                                let is_me = my_id.as_ref() == Some(&p.id);
                                let is_active = p.id == view.active_player_id;
                                let b = status_badge_label(p.status, p.frozen);
                                let cls = if is_active {
                                    "panel-card flip7-seat active-turn"
                                } else if is_me {
                                    "panel-card flip7-seat is-me"
                                } else {
                                    "panel-card flip7-seat"
                                };
                                view! {
                                    <div class=cls>
                                        <div class="opp-head">
                                            <AvatarChip avatar=p.avatar size_class="avatar-xs" />
                                            <span class="opp-name">
                                                {p.name}
                                                {is_me.then(|| view! { <span class="badge-you">"YOU"</span> })}
                                                {p.is_bot.then(|| view! { <span class="badge-bot-sm">"BOT"</span> })}
                                                {b.map(|lbl| view! { <span class="badge-cabo">{lbl}</span> })}
                                                {p.has_second_chance.then(|| view! { <span class="sum-badge badge-good">"2ND"</span> })}
                                            </span>
                                            <span class="opp-score">{format!("Live +{} · Tot {}", p.live_round_score, p.total_score)}</span>
                                        </div>
                                        <div class="flip7-card-row">
                                            {p.cards.into_iter().map(|c| {
                                                view! {
                                                    <ModCard
                                                        card_key=c.card_key
                                                        label=c.label
                                                        accent_hex=Some(c.accent_hex)
                                                        size_class="card-xs"
                                                    />
                                                }
                                            }).collect_view()}
                                            <span class="flip7-count-chip">{format!("{}/7", p.number_count)}</span>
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
fn Flip7TvStage(view: Flip7TvView) -> impl IntoView {
    let active_name = lookup_name(
        view.players.iter().map(|p| (&p.id, p.name.as_str())),
        &view.active_player_id,
    );
    let status = match view.phase {
        Flip7Phase::Playing => format!("{active_name}'s turn · Deck {}", view.deck_count),
        Flip7Phase::RoundEnd => format!("ROUND {} COMPLETE", view.round_number),
        Flip7Phase::GameOver => "FLIP 7 CHAMPION!".to_owned(),
    };
    let winners = view.winner_ids.clone();

    view! {
        <section class="tv-stage" data-testid="tv-flip7-stage">
            <GameTvTopBar
                game_id=game_flip7::GAME_ID
                default_title="Flip 7"
                round_label=format!("ROUND {}", view.round_number)
                status_text=status
            />
            <EventTicker />

            <div class="tv-arena-grid">
                <div class="tv-seats-grid">
                    {view.players.iter().map(|p| {
                        let is_active = p.id == view.active_player_id && view.phase == Flip7Phase::Playing;
                        let b = status_badge_label(p.status, p.frozen);
                        let cls = if is_active { "tv-seat active-spotlight" } else { "tv-seat" };
                        view! {
                            <div class=cls>
                                <div class="tv-seat-head">
                                    <AvatarChip avatar=p.avatar size_class="avatar-md" />
                                    <div class="tv-seat-meta">
                                        <div class="tv-seat-name">
                                            {p.name.clone()}
                                            {b.map(|lbl| view! { <span class="badge-cabo">{lbl}</span> })}
                                            {p.has_second_chance.then(|| view! { <span class="sum-badge badge-good">"2ND"</span> })}
                                        </div>
                                        <div class="tv-seat-score">{format!("Live +{} · Total {} · {}/7", p.live_round_score, p.total_score, p.number_count)}</div>
                                    </div>
                                </div>
                                <div class="tv-seat-cards">
                                    {p.cards.iter().cloned().map(|c| {
                                        view! { <ModCard card_key=c.card_key label=c.label accent_hex=Some(c.accent_hex) size_class="card-tv-sm" /> }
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
