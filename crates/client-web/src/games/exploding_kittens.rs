use crate::components::{AvatarChip, EventTicker, ModCard, RoundControlsFooter};
use crate::games::{GamePhoneHeader, GameTvTopBar, SimpleScoreRow, SpectatorBanner, lookup_name};
use crate::state::AppState;
use game_exploding_kittens::{EkAction, EkCardKind, EkPhase, EkPlayerView, EkTvView};
use leptos::prelude::*;
use platform_core::{PlayerId, SfxCue};

pub fn render_phone(state: AppState, view_json: serde_json::Value) -> AnyView {
    let Ok(v) = serde_json::from_value::<EkPlayerView>(view_json) else {
        return view! { <div class="panel-card loading-panel">"Loading Exploding Kittens…"</div> }
            .into_any();
    };
    view! { <EkPhoneView state=state view=v /> }.into_any()
}

pub fn render_tv(_state: AppState, view_json: serde_json::Value) -> AnyView {
    let Ok(v) = serde_json::from_value::<EkTvView>(view_json) else {
        return view! { <div class="tv-boot-card">"Loading Exploding Kittens Stage…"</div> }
            .into_any();
    };
    view! { <EkTvStage view=v /> }.into_any()
}

#[component]
fn EkPhoneView(state: AppState, view: EkPlayerView) -> impl IntoView {
    let selected = RwSignal::new(Vec::<usize>::new());
    let target_player = RwSignal::new(Option::<PlayerId>::None);
    let insert_pos = RwSignal::new(0usize);

    let is_spectator = state.is_spectator();
    let is_host = state.is_host();
    let my_id = state.player_id.get();
    let is_my_turn = !is_spectator
        && view.viewer_alive
        && match &view.phase {
            EkPhase::PlayerTurn => my_id.as_ref() == Some(&view.active_player_id),
            EkPhase::FavorGiveCard { target_player, .. } => my_id.as_ref() == Some(target_player),
            EkPhase::DefuseInsert { player } => my_id.as_ref() == Some(player),
            EkPhase::Combo3Guess { requester, .. } => my_id.as_ref() == Some(requester),
            EkPhase::Combo5Pick { requester, .. } => my_id.as_ref() == Some(requester),
            EkPhase::NopeWindow => view.can_pass_nope,
            EkPhase::RoundEnd | EkPhase::GameOver => false,
        };

    let active_name = lookup_name(
        view.players.iter().map(|p| (&p.id, p.name.as_str())),
        &view.active_player_id,
    );
    let turn_label = match &view.phase {
        EkPhase::PlayerTurn => {
            if is_my_turn {
                "YOUR TURN".to_owned()
            } else {
                format!("{active_name}'s turn")
            }
        }
        EkPhase::NopeWindow => "NOPE / PASS?".to_owned(),
        EkPhase::FavorGiveCard { .. } => "FAVOR PICK".to_owned(),
        EkPhase::DefuseInsert { .. } => "DEFUSE!".to_owned(),
        EkPhase::Combo3Guess { .. } => "NAME CARD".to_owned(),
        EkPhase::Combo5Pick { .. } => "DISCARD PICK".to_owned(),
        EkPhase::RoundEnd => "ROUND OVER".to_owned(),
        EkPhase::GameOver => "GAME OVER".to_owned(),
    };

    let alive_opps: Vec<(PlayerId, String)> = view
        .players
        .iter()
        .filter(|p| p.alive && my_id.as_ref() != Some(&p.id))
        .map(|p| (p.id.clone(), p.name.clone()))
        .collect();

    view! {
        <section class="table-screen game-ek" data-testid="game-stage-exploding-kittens">
            <GamePhoneHeader
                game_id=game_exploding_kittens::GAME_ID
                default_title="Exploding Kittens"
                round_label=format!("R{}", view.round_number)
                turn_label=turn_label
                is_my_turn=is_my_turn || view.can_pass_nope
            />
            {is_spectator.then(|| view! { <SpectatorBanner /> })}

            {if matches!(view.phase, EkPhase::RoundEnd | EkPhase::GameOver) {
                let is_over = matches!(view.phase, EkPhase::GameOver);
                let winners = view.winner_ids.clone();
                view! {
                    <div class="summary-overlay-flow">
                        <div class="summary-card" data-testid="round-summary">
                            <div class="summary-header">
                                <span class="summary-eyebrow">{if is_over { "MATCH COMPLETE" } else { "ROUND COMPLETE" }}</span>
                                <h2 class="summary-title">{format!("Round {} Survivors", view.round_number)}</h2>
                            </div>
                            {view.last_round_summary.map(|sum| view! {
                                <div class="summary-rows">
                                    {sum.player_results.into_iter().map(|res| {
                                        let cls = if res.is_round_winner { "summary-player-row highlight" } else { "summary-player-row" };
                                        view! {
                                            <div class=cls>
                                                <div class="summary-player-top">
                                                    <span class="summary-player-name">
                                                        {res.name}
                                                        {(!res.survived).then(|| view! { <span class="sum-badge badge-bad">"BOOM"</span> })}
                                                        {res.is_round_winner.then(|| view! { <span class="badge-crown">"WIN"</span> })}
                                                    </span>
                                                    <div class="summary-scores">
                                                        <span class="sum-total">{format!("Wins: {}", res.rounds_won)}</span>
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
                                            score_text=format!("{} wins", p.rounds_won)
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
                let phase = view.phase.clone();
                let hand = view.your_hand.clone();
                let deck_count = view.deck_count;
                let ek_left = view.exploding_kittens_in_deck;
                let party_pack = view.party_pack_active;
                let turns_owed = view.turns_owed;
                let can_nope = view.can_nope && !is_spectator;
                let can_pass_nope = view.can_pass_nope && !is_spectator;
                let hand_for_single = hand.clone();
                let hand_for_combo = hand.clone();
                let hand_for_favor = hand.clone();
                let hand_for_give = hand.clone();
                let hand_for_disabled_single = hand.clone();
                let hand_for_disabled_favor = hand.clone();
                let discard_list = view.discard_list.clone();
                let combo5_len = view.combo5_eligible_len;
                let combos_enabled = view.rules.combos_enabled;
                let pending_summary = view.nope_prompt_summary.clone();

                view! {
                    <div class="table-play-flow">
                        <div class="status-ribbon-row">
                            <span class="pill-chip pill-danger">{format!("💣 {ek_left} {} IN {deck_count}", if ek_left == 1 { "KITTEN" } else { "KITTENS" })}</span>
                            {(turns_owed > 1).then(|| view! {
                                <span class="pill-chip pill-warn">{format!("TURNS OWED: {turns_owed}")}</span>
                            })}
                            {party_pack.then(|| view! {
                                <span class="pill-chip pill-good">"PARTY PACK"</span>
                            })}
                        </div>

                        {(!view.viewer_alive && !is_spectator).then(|| view! {
                            <div class="spectator-banner">"YOU EXPLODED — watching the survivors!"</div>
                        })}

                        <div class="opponents-strip">
                            {view.players.iter().filter(|p| my_id.as_ref() != Some(&p.id)).map(|opp| {
                                let is_active = opp.id == view.active_player_id && matches!(phase, EkPhase::PlayerTurn);
                                let cls = if !opp.alive {
                                    "opp-panel eliminated"
                                } else if is_active {
                                    "opp-panel active-turn"
                                } else {
                                    "opp-panel"
                                };
                                view! {
                                    <div class=cls>
                                        <div class="opp-head">
                                            <AvatarChip avatar=opp.avatar size_class="avatar-xs" />
                                            <span class="opp-name">
                                                {opp.name.clone()}
                                                {(!opp.alive).then(|| view! { <span class="sum-badge badge-bad">"OUT"</span> })}
                                                {opp.awaiting_nope.then(|| view! { <span class="sum-badge badge-neutral">"WAIT"</span> })}
                                            </span>
                                            <span class="opp-score">{format!("{}c · {}W", opp.hand_count, opp.rounds_won)}</span>
                                        </div>
                                    </div>
                                }
                            }).collect_view()}
                        </div>

                        <div class="center-table">
                            <button
                                type="button"
                                class=if is_my_turn { "pile-btn action-glow" } else { "pile-btn" }
                                data-testid="ek-draw-btn"
                                disabled=!is_my_turn
                                on:click=move |_| {
                                    selected.set(Vec::new());
                                    state.send_game_action(&EkAction::DrawCard);
                                }
                            >
                                <ModCard card_key="back".to_owned() label="DRAW".to_owned() size_class="card-sm" face_down=true />
                                <span class="pile-label">{format!("DRAW ({deck_count})")}</span>
                            </button>

                            <div class="pile-btn">
                                {match view.discard_top {
                                    Some(top) => view! {
                                        <ModCard
                                            card_key=top.as_key().to_owned()
                                            label=top.label().to_owned()
                                            sublabel=Some(top.sublabel().to_owned())
                                            accent_hex=Some(top.accent_hex().to_owned())
                                            size_class="card-sm"
                                        />
                                    }.into_any(),
                                    None => view! { <div class="empty-pile">"—"</div> }.into_any(),
                                }}
                                <span class="pile-label">"DISCARD"</span>
                            </div>
                        </div>

                        <EventTicker />

                        // STRICT turn-based Nope/Pass window — NO timer!
                        {(matches!(phase, EkPhase::NopeWindow)).then(|| view! {
                            <div class="sub-picker-panel nope-window-panel" data-testid="ek-nope-window">
                                <div class="sub-picker-head">
                                    <span>{pending_summary.clone().unwrap_or_else(|| "Action played — Nope or Pass?".to_owned())}</span>
                                    <span class="pill-chip">{format!("NOPE ×{}", view.nope_count)}</span>
                                </div>
                                {(can_nope || can_pass_nope).then(|| view! {
                                    <div class="action-grid-2">
                                        <button
                                            type="button"
                                            class="btn btn-cabo btn-lg"
                                            data-testid="ek-play-nope-btn"
                                            disabled=!can_nope
                                            on:click=move |_| {
                                                state.play_cue(SfxCue::ButtonTap);
                                                state.send_game_action(&EkAction::PlayNope);
                                            }
                                        >"NOPE!"</button>
                                        <button
                                            type="button"
                                            class="btn btn-secondary btn-lg"
                                            data-testid="ek-pass-nope-btn"
                                            disabled=!can_pass_nope
                                            on:click=move |_| {
                                                state.play_cue(SfxCue::ButtonTap);
                                                state.send_game_action(&EkAction::PassNope);
                                            }
                                        >"Pass (Allow)"</button>
                                    </div>
                                })}
                                {(!(can_nope || can_pass_nope)).then(|| view! {
                                    <div class="waiting-note">"Waiting for other players to Pass or Nope (no timer)…"</div>
                                })}
                            </div>
                        })}

                        // Defuse secret re-insertion prompt
                        {match &phase {
                            EkPhase::DefuseInsert { player } if my_id.as_ref() == Some(player) && !is_spectator => {
                                let max_pos = deck_count;
                                Some(view! {
                                    <div class="sub-picker-panel" data-testid="ek-defuse-panel">
                                        <div class="sub-picker-head"><span>"DEFUSED! Secretly re-insert the Kitten:"</span></div>
                                        <div class="target-picker-row">
                                            <button type="button" class="btn btn-cabo btn-sm" data-testid="ek-insert-pos-0" on:click=move |_| state.send_game_action(&EkAction::InsertKitten { position: 0 })>"Top (0)"</button>
                                            <button type="button" class="btn btn-secondary btn-sm" data-testid=format!("ek-insert-pos-{}", max_pos / 2) on:click=move |_| state.send_game_action(&EkAction::InsertKitten { position: max_pos / 2 })>"Middle"</button>
                                            <button type="button" class="btn btn-primary btn-sm" data-testid=format!("ek-insert-pos-{max_pos}") on:click=move |_| state.send_game_action(&EkAction::InsertKitten { position: max_pos })>{format!("Bottom ({max_pos})")}</button>
                                        </div>
                                        <div class="save-preset-row">
                                            <input
                                                type="number"
                                                class="stepper-input"
                                                data-testid="ek-insert-range"
                                                min="0"
                                                max=max_pos.to_string()
                                                prop:value=move || insert_pos.get().min(max_pos).to_string()
                                                on:input=move |ev| {
                                                    if let Ok(p) = event_target_value(&ev).parse::<usize>() {
                                                        insert_pos.set(p.min(max_pos));
                                                    }
                                                }
                                            />
                                            <button
                                                type="button"
                                                class="btn btn-primary btn-sm"
                                                data-testid="ek-insert-confirm-btn"
                                                on:click=move |_| state.send_game_action(&EkAction::InsertKitten {
                                                    position: insert_pos.get_untracked().min(max_pos),
                                                })
                                            >"Hide Kitten"</button>
                                        </div>
                                    </div>
                                }.into_any())
                            }
                            EkPhase::FavorGiveCard { target_player: tp, .. } if my_id.as_ref() == Some(tp) && !is_spectator => {
                                Some(view! {
                                    <div class="sub-picker-panel" data-testid="ek-favor-give-panel">
                                        <div class="sub-picker-head"><span>"Pick a card to give away (Favor):"</span></div>
                                        <div class="target-picker-row">
                                            {hand_for_give.into_iter().map(|kind| {
                                                let test_id = format!("ek-favor-give-{}", kind.as_key());
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="btn btn-secondary btn-xs"
                                                        data-testid=test_id
                                                        on:click=move |_| state.send_game_action(&EkAction::GiveFavorCard { card: kind })
                                                    >{kind.label()}</button>
                                                }
                                            }).collect_view()}
                                        </div>
                                    </div>
                                }.into_any())
                            }
                            EkPhase::Combo3Guess { requester, .. } if my_id.as_ref() == Some(requester) && !is_spectator => {
                                Some(view! {
                                    <div class="sub-picker-panel" data-testid="ek-combo3-panel">
                                        <div class="sub-picker-head"><span>"Name a card to steal:"</span></div>
                                        <div class="target-picker-row">
                                            {EkCardKind::all_kinds().into_iter().filter(|k| *k != EkCardKind::ExplodingKitten).map(|kind| {
                                                let test_id = format!("ek-guess-card-{}", kind.as_key());
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="btn btn-secondary btn-xs"
                                                        data-testid=test_id
                                                        on:click=move |_| state.send_game_action(&EkAction::GuessComboCard { card: kind })
                                                    >{kind.label()}</button>
                                                }
                                            }).collect_view()}
                                        </div>
                                    </div>
                                }.into_any())
                            }
                            EkPhase::Combo5Pick { requester, .. } if my_id.as_ref() == Some(requester) && !is_spectator => {
                                Some(view! {
                                    <div class="sub-picker-panel" data-testid="ek-combo5-panel">
                                        <div class="sub-picker-head"><span>"Pick a card from Discard:"</span></div>
                                        <div class="target-picker-row">
                                            {discard_list.into_iter().take(combo5_len).enumerate().map(|(didx, kind)| {
                                                let test_id = format!("ek-discard-pick-{didx}");
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="btn btn-primary btn-xs"
                                                        data-testid=test_id
                                                        on:click=move |_| state.send_game_action(&EkAction::PickDiscardCard { discard_index: didx })
                                                    >{format!("#{}: {}", didx + 1, kind.label())}</button>
                                                }
                                            }).collect_view()}
                                        </div>
                                    </div>
                                }.into_any())
                            }
                            _ => None,
                        }}

                        {(!is_spectator && view.viewer_alive).then(|| view! {
                            <div class="my-hand-panel">
                                <div class="stage-prompt-bar">
                                    <span class="stage-prompt-text">
                                        {if is_my_turn {
                                            "Play action/combo cards, or Draw to end turn"
                                        } else {
                                            "Your hand"
                                        }}
                                    </span>
                                    <span class="my-score-chip">{format!("{} cards", hand.len())}</span>
                                </div>

                                {(is_my_turn && !alive_opps.is_empty()).then(|| view! {
                                    <div class="target-picker-row">
                                        <span class="field-label">"Target:"</span>
                                        {alive_opps.iter().map(|(oid, oname)| {
                                            let oid_s = oid.clone();
                                            let oid_chk = oid.clone();
                                            let test_id = format!("ek-target-{}", oid.as_str());
                                            let active = move || target_player.get().as_ref() == Some(&oid_chk);
                                            view! {
                                                <button
                                                    type="button"
                                                    class=move || if active() { "btn btn-cabo btn-xs" } else { "btn btn-ghost btn-xs" }
                                                    data-testid=test_id
                                                    on:click=move |_| target_player.set(Some(oid_s.clone()))
                                                >{oname.clone()}</button>
                                            }
                                        }).collect_view()}
                                    </div>
                                })}

                                <div class="hand-fan-grid">
                                    {hand.into_iter().enumerate().map(|(idx, kind)| {
                                        let test_id = format!("ek-hand-card-{idx}");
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
                                                    card_key=kind.as_key().to_owned()
                                                    label=kind.label().to_owned()
                                                    sublabel=Some(kind.sublabel().to_owned())
                                                    accent_hex=Some(kind.accent_hex().to_owned())
                                                    size_class="card-sm"
                                                />
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>

                                <div class="action-grid-3">
                                    <button
                                        type="button"
                                        class="btn btn-primary btn-md"
                                        data-testid="ek-play-card-btn"
                                        disabled=move || {
                                            let sel = selected.get();
                                            !is_my_turn
                                                || sel.len() != 1
                                                || !hand_for_disabled_single.get(sel[0]).is_some_and(|k| k.is_single_action())
                                        }
                                        on:click=move |_| {
                                            if let Some(&idx) = selected.get_untracked().first()
                                                && let Some(&card) = hand_for_single.get(idx)
                                            {
                                                selected.set(Vec::new());
                                                state.send_game_action(&EkAction::PlayCard { card });
                                            }
                                        }
                                    >"Play Card"</button>

                                    <button
                                        type="button"
                                        class="btn btn-secondary btn-md"
                                        data-testid="ek-play-favor-btn"
                                        disabled=move || {
                                            let sel = selected.get();
                                            !is_my_turn
                                                || sel.len() != 1
                                                || target_player.get().is_none()
                                                || hand_for_disabled_favor.get(sel[0]).copied() != Some(EkCardKind::Favor)
                                        }
                                        on:click=move |_| {
                                            if let Some(tp) = target_player.get_untracked()
                                                && let Some(&idx) = selected.get_untracked().first()
                                                && hand_for_favor.get(idx).copied() == Some(EkCardKind::Favor)
                                            {
                                                selected.set(Vec::new());
                                                state.send_game_action(&EkAction::PlayFavor { target_player: tp });
                                            }
                                        }
                                    >"Play Favor"</button>

                                    <button
                                        type="button"
                                        class="btn btn-cabo btn-md"
                                        data-testid="ek-play-combo-btn"
                                        disabled=move || {
                                            let n = selected.get().len();
                                            !is_my_turn || !combos_enabled || !matches!(n, 2 | 3 | 5)
                                        }
                                        on:click=move |_| {
                                            let cards: Vec<EkCardKind> = selected
                                                .get_untracked()
                                                .into_iter()
                                                .filter_map(|i| hand_for_combo.get(i).copied())
                                                .collect();
                                            let tp = if cards.len() == 2 || cards.len() == 3 {
                                                target_player.get_untracked()
                                            } else {
                                                None
                                            };
                                            selected.set(Vec::new());
                                            state.send_game_action(&EkAction::PlayCombo {
                                                cards,
                                                target_player: tp,
                                                named_card: None,
                                                discard_index: None,
                                            });
                                        }
                                    >{move || format!("Combo ({})", selected.get().len())}</button>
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
fn EkTvStage(view: EkTvView) -> impl IntoView {
    let active_name = lookup_name(
        view.players.iter().map(|p| (&p.id, p.name.as_str())),
        &view.active_player_id,
    );
    let status = match &view.phase {
        EkPhase::PlayerTurn => format!("{active_name}'s turn · {} turns owed", view.turns_owed),
        EkPhase::NopeWindow => view
            .nope_prompt_summary
            .clone()
            .unwrap_or_else(|| "NOPE WINDOW".to_owned()),
        EkPhase::DefuseInsert { .. } => "DEFUSING & RE-INSERTING KITTEN…".to_owned(),
        EkPhase::RoundEnd => format!("ROUND {} COMPLETE", view.round_number),
        EkPhase::GameOver => "EXPLODING KITTENS CHAMPION!".to_owned(),
        _ => "RESOLVING ACTION…".to_owned(),
    };
    let winners = view.winner_ids.clone();

    view! {
        <section class="tv-stage" data-testid="tv-exploding-kittens-stage">
            <GameTvTopBar
                game_id=game_exploding_kittens::GAME_ID
                default_title="Exploding Kittens"
                round_label=format!("ROUND {}", view.round_number)
                status_text=status
            />
            <EventTicker />

            <div class="status-ribbon-row">
                <span class="pill-chip pill-danger">{format!("💣 {} {} LEFT", view.exploding_kittens_in_deck, if view.exploding_kittens_in_deck == 1 { "KITTEN" } else { "KITTENS" })}</span>
                {view.party_pack_active.then(|| view! { <span class="pill-chip pill-good">"PARTY PACK"</span> })}
            </div>

            <div class="tv-arena-grid">
                <div class="tv-table-main">
                    <div class="tv-center-piles">
                        <div class="tv-pile">
                            <ModCard card_key="back".to_owned() label="DRAW".to_owned() size_class="card-tv" face_down=true />
                            <span class="tv-pile-label">{format!("DECK · {}", view.deck_count)}</span>
                        </div>
                        <div class="tv-pile">
                            {match view.discard_top {
                                Some(top) => view! {
                                    <ModCard
                                        card_key=top.as_key().to_owned()
                                        label=top.label().to_owned()
                                        sublabel=Some(top.sublabel().to_owned())
                                        accent_hex=Some(top.accent_hex().to_owned())
                                        size_class="card-tv"
                                    />
                                }.into_any(),
                                None => view! { <div class="empty-pile empty-pile-tv">"—"</div> }.into_any(),
                            }}
                            <span class="tv-pile-label">"DISCARD"</span>
                        </div>
                    </div>

                    <div class="tv-seats-grid">
                        {view.players.iter().map(|p| {
                            let is_active = p.id == view.active_player_id && matches!(view.phase, EkPhase::PlayerTurn);
                            let cls = if !p.alive {
                                "tv-seat eliminated"
                            } else if is_active {
                                "tv-seat active-spotlight"
                            } else {
                                "tv-seat"
                            };
                            view! {
                                <div class=cls>
                                    <div class="tv-seat-head">
                                        <AvatarChip avatar=p.avatar size_class="avatar-md" />
                                        <div class="tv-seat-meta">
                                            <div class="tv-seat-name">
                                                {p.name.clone()}
                                                {(!p.alive).then(|| view! { <span class="sum-badge badge-bad">"BOOM"</span> })}
                                                {p.awaiting_nope.then(|| view! { <span class="sum-badge badge-neutral">"NOPE?"</span> })}
                                            </div>
                                            <div class="tv-seat-score">{format!("{} cards · {} wins", p.hand_count, p.rounds_won)}</div>
                                        </div>
                                    </div>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                </div>

                <aside class="tv-scoreboard-side panel-card">
                    <div class="tv-section-label">"SURVIVORS"</div>
                    <div class="scoreboard-list">
                        {view.players.into_iter().enumerate().map(|(i, p)| {
                            let is_win = winners.contains(&p.id);
                            view! {
                                <SimpleScoreRow
                                    rank_label=if is_win { "★".to_owned() } else { format!("#{}", i + 1) }
                                    avatar=p.avatar
                                    name=p.name
                                    is_bot=p.is_bot
                                    score_text=format!("{} wins", p.rounds_won)
                                    is_winner=is_win
                                    badge=if !p.alive { Some("OUT".to_owned()) } else { None }
                                />
                            }
                        }).collect_view()}
                    </div>
                </aside>
            </div>
        </section>
    }
}
