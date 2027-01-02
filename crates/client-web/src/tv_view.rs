use crate::components::{
    CardBack, CardFace, CharacterAvatar, ConnectionBadge, EventTicker, GlobalSettingsModal,
    MuteButton, RoundSummaryCard, RulesSummaryChips, ScoreboardList, SettingsButton, TvPlayerHud,
    ability_name,
};
use crate::games::render_game_tv;
use crate::packs::{apply_pack_theme, has_custom_title, localized_title};
use crate::state::AppState;
use game_cabo::{CaboPhase, TurnStage};
use leptos::prelude::*;
use platform_core::RoomStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TvMode {
    Connecting,
    Lobby,
    Stage,
    LoadingStage,
}

fn set_tv_game_theme(game_id: Option<&str>) {
    if let Some(root) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    {
        match game_id {
            Some(gid) => {
                let _ = root.set_attribute("data-game-theme", gid);
            }
            None => {
                let _ = root.remove_attribute("data-game-theme");
            }
        }
    }
}

#[component]
pub fn TvView() -> impl IntoView {
    let state = expect_context::<AppState>();

    // Apply per-game design language + Visual Pack overrides reactively.
    Effect::new(move |_| {
        let gid = state.room.get().and_then(|r| r.selected_game_id);
        set_tv_game_theme(gid.as_deref());
        let pack = state.active_pack();
        apply_pack_theme(pack.as_ref());
    });

    let mode = Memo::new(move |_| {
        let Some(room) = state.room.get() else {
            return TvMode::Connecting;
        };
        match room.status {
            RoomStatus::Lobby => TvMode::Lobby,
            RoomStatus::Playing | RoomStatus::GameOver => {
                let Some(selected_id) = room.selected_game_id.as_deref() else {
                    return TvMode::Lobby;
                };
                if selected_id == game_cabo::GAME_ID {
                    if state.cabo_tv_view.get().is_some() {
                        TvMode::Stage
                    } else {
                        TvMode::LoadingStage
                    }
                } else if state
                    .active_game_state
                    .get()
                    .is_some_and(|(gid, _)| gid == selected_id)
                {
                    TvMode::Stage
                } else {
                    TvMode::LoadingStage
                }
            }
        }
    });

    view! {
        <div class=move || if state.reduced_motion.get() { "tv-shell reduced-motion" } else { "tv-shell" }>
            {move || match mode.get() {
                TvMode::Connecting => view! {
                    <div class="tv-boot-card">
                        <div class="hero-kicker">"PLAYLINK STUDIO MIRROR"</div>
                        <h1 class="tv-title">"OFFLINE ARENA"</h1>
                        <p class="muted-text">"Connecting to local game server…"</p>
                        <ConnectionBadge />
                    </div>
                }.into_any(),
                TvMode::Lobby => view! { <TvLobbyView /> }.into_any(),
                TvMode::Stage => view! {
                    {move || {
                        let selected_id = state
                            .room
                            .get()
                            .and_then(|r| r.selected_game_id)
                            .unwrap_or_default();
                        if selected_id == game_cabo::GAME_ID {
                            view! { <TvCaboStage /> }.into_any()
                        } else if let Some((gid, view_json)) = state.active_game_state.get()
                            && gid == selected_id
                        {
                            view! {
                                <div class="tv-hud-wrapper">
                                    <TvPlayerHud />
                                    {render_game_tv(state, &gid, view_json)}
                                </div>
                            }.into_any()
                        } else {
                            view! {
                                <div class="tv-boot-card">
                                    <h1 class="tv-title">"Setting up Stage…"</h1>
                                </div>
                            }.into_any()
                        }
                    }}
                }.into_any(),
                TvMode::LoadingStage => view! {
                    <div class="tv-boot-card">
                        <h1 class="tv-title">"Setting up Stage…"</h1>
                    </div>
                }.into_any(),
            }}
            <GlobalSettingsModal />
        </div>
    }
}

#[component]
fn TvLobbyView() -> impl IntoView {
    let state = expect_context::<AppState>();
    let qr_svg = move || state.qr_svg.get();
    let join_url = move || {
        state
            .host_urls
            .get()
            .into_iter()
            .next()
            .or_else(|| web_sys::window().and_then(|w| w.location().origin().ok()))
            .unwrap_or_default()
    };
    let mdns = move || state.mdns_url.get();

    let game_pill_info = move || {
        let Some(desc) = state.active_game_descriptor() else {
            return ("CHOOSE A GAME".to_owned(), false);
        };
        let pack = state.active_pack_for(&desc.id);
        (
            localized_title(pack.as_ref(), &desc.name),
            has_custom_title(pack.as_ref()),
        )
    };

    view! {
        <section class="tv-lobby" data-testid="tv-lobby">
            <header class="tv-topbar">
                <div class="tv-brand">
                    <span class="tv-brand-mark">"OFFLINE ARENA"</span>
                    <span
                        class="tv-game-pill"
                        data-testid=move || if game_pill_info().1 { Some("pack-custom-title") } else { None }
                    >
                        {move || game_pill_info().0}
                    </span>
                </div>
                <div class="tv-top-right">
                    <span class="tv-room-badge" data-testid="tv-room-code">
                        {move || format!(
                            "ROOM {}",
                            state.room.get().map(|r| r.room_code.as_str().to_owned()).unwrap_or_default()
                        )}
                    </span>
                    <ConnectionBadge />
                    <SettingsButton />
                    <MuteButton />
                </div>
            </header>

            <div class="tv-lobby-grid">
                <aside class="tv-join-card">
                    <div class="tv-join-kicker">"SCAN TO JOIN ON YOUR PHONE"</div>
                    <div class="tv-qr-frame" inner_html=qr_svg></div>
                    <div class="tv-url-main" data-testid="tv-join-url">{join_url}</div>
                    {move || mdns().map(|u| view! {
                        <div class="tv-url-mdns">{format!("or {u}")}</div>
                    })}
                    <div class="tv-wifi-strip">
                        "Same Wi-Fi · No internet needed · Tap 'Keep Wi-Fi' if prompted or pause VPN"
                    </div>
                </aside>

                <div class="tv-stage-right">
                    {move || {
                        let room = state.room.get();
                        let has_game = room.as_ref().and_then(|r| r.selected_game_id.as_ref()).is_some();
                        if has_game {
                            let rules = room.map(|r| r.active_rules).unwrap_or_default();
                            view! {
                                <div class="tv-rules-banner">
                                    <div class="tv-section-label">"ACTIVE HOUSE RULES"</div>
                                    <RulesSummaryChips rules=rules />
                                </div>
                            }.into_any()
                        } else {
                            let catalog = state.game_catalog.get();
                            view! {
                                <div class="tv-rules-banner">
                                    <div class="tv-section-label">"8 PARTY GAMES READY — PICK ONE ON THE HOST PHONE"</div>
                                    <div class="tv-catalog-strip">
                                        {catalog.into_iter().map(|d| view! {
                                            <span class="rule-chip">{d.name}</span>
                                        }).collect_view()}
                                    </div>
                                </div>
                            }.into_any()
                        }
                    }}

                    <div class="tv-roster-panel">
                        {move || {
                            let room = state.room.get();
                            let players = room.as_ref().map(|r| r.players.clone()).unwrap_or_default();
                            let spectators = room.as_ref().map(|r| r.spectators.clone()).unwrap_or_default();
                            let max_seats = room.as_ref().map(|r| r.max_seats).unwrap_or(8);
                            let count = players.len();
                            view! {
                                <div class="tv-section-label">{format!("PLAYERS ON STAGE ({count}/{max_seats})")}</div>
                                {if players.is_empty() {
                                    view! {
                                        <div class="tv-empty-stage">
                                            "Waiting for the first player to scan the QR code…"
                                        </div>
                                    }.into_any()
                                } else {
                                    view! {
                                        <div class="tv-players-grid">
                                            {players.into_iter().map(|p| {
                                                let card_style = format!("--seat-color: {};", p.avatar_profile.base_color);
                                                view! {
                                                    <div class="tv-player-card" style=card_style>
                                                        <CharacterAvatar avatar=p.avatar profile=Some(p.avatar_profile) size_class="avatar-lg" name_label=Some(p.name.clone()) />
                                                        <div class="tv-player-name">{p.name}</div>
                                                        <div class="tv-player-badges">
                                                            {p.is_host.then(|| view! { <span class="badge-host">"HOST"</span> })}
                                                            {p.is_bot.then(|| view! { <span class="badge-bot">"BOT"</span> })}
                                                            {(!p.connected && !p.is_bot).then(|| view! { <span class="badge-offline">"OFFLINE"</span> })}
                                                        </div>
                                                    </div>
                                                }
                                            }).collect_view()}
                                        </div>
                                    }.into_any()
                                }}
                                {(!spectators.is_empty()).then(|| view! {
                                    <div class="spectator-strip">
                                        {format!(
                                            "Spectators ({}): {}",
                                            spectators.len(),
                                            spectators.into_iter().map(|s| s.name).collect::<Vec<_>>().join(", ")
                                        )}
                                    </div>
                                })}
                            }
                        }}
                    </div>

                    <EventTicker />
                </div>
            </div>
        </section>
    }
}

#[component]
fn TvCaboStage() -> impl IntoView {
    let state = expect_context::<AppState>();

    view! {
        {move || {
            let Some(view) = state.cabo_tv_view.get() else {
                return view! { <div class="tv-boot-card">"Loading stage…"</div> }.into_any();
            };
            let room = state.room.get();
            let room_code = room
                .as_ref()
                .map(|r| r.room_code.as_str().to_owned())
                .unwrap_or_default();
            let room_players = room.as_ref().map(|r| r.players.clone()).unwrap_or_default();
            let active_rules = room.map(|r| r.active_rules).unwrap_or_default();
            let pack = state.active_pack_for(game_cabo::GAME_ID);
            let cabo_title = localized_title(pack.as_ref(), "CABO");
            let is_custom = has_custom_title(pack.as_ref());

            let active_name = view
                .players
                .iter()
                .find(|p| p.id == view.active_player_id)
                .map(|p| p.name.clone())
                .unwrap_or_default();

            let cabo_caller_name = view.cabo_caller_id.as_ref().and_then(|cid| {
                view.players
                    .iter()
                    .find(|p| &p.id == cid)
                    .map(|p| p.name.clone())
            });

            let stage_status = match view.phase {
                CaboPhase::InitialPeek => "INITIAL PEEK — CHECK 2 CARDS ON YOUR PHONE".to_owned(),
                CaboPhase::Playing => {
                    if let Some(ab) = view.pending_ability {
                        format!("{active_name} is using {}!", ability_name(ab))
                    } else if view.drawn_from_discard {
                        match view.drawn_discard_card {
                            Some(v) => format!("{active_name} took {v} from the Discard Pile"),
                            None => format!("{active_name} took from the Discard Pile"),
                        }
                    } else if view.active_has_drawn_card {
                        format!("{active_name} drew a card from the Deck…")
                    } else {
                        match view.turn_stage {
                            TurnStage::ChooseAction => format!("{active_name}'s turn"),
                            _ => format!("{active_name}'s turn"),
                        }
                    }
                }
                CaboPhase::RoundEnd => format!("ROUND {} COMPLETE", view.round_number),
                CaboPhase::GameOver => "CHAMPION CROWNED!".to_owned(),
            };

            view! {
                <section class="tv-stage" data-testid="tv-cabo-stage">
                    <header class="tv-topbar">
                        <div class="tv-brand">
                            <span
                                class="tv-brand-mark"
                                data-testid=if is_custom { Some("pack-custom-title") } else { None }
                            >{cabo_title}</span>
                            <span class="tv-round-pill">{format!("ROUND {}", view.round_number)}</span>
                            <span class="tv-status-pill">{stage_status}</span>
                        </div>
                        <div class="tv-top-right">
                            <span class="tv-room-badge">{format!("ROOM {room_code}")}</span>
                            <ConnectionBadge />
                            <SettingsButton />
                            <MuteButton />
                        </div>
                    </header>

                    <TvPlayerHud />

                    {cabo_caller_name.filter(|_| view.phase == CaboPhase::Playing).map(|cname| {
                        let left = view.turns_remaining_after_cabo.unwrap_or(0);
                        view! {
                            <div class="tv-cabo-banner">
                                {format!("CABO CALLED BY {cname}! — {left} FINAL TURN(S) REMAINING")}
                            </div>
                        }
                    })}

                    {if matches!(view.phase, CaboPhase::RoundEnd | CaboPhase::GameOver) {
                        let is_over = view.phase == CaboPhase::GameOver;
                        view! {
                            <div class="tv-summary-layout">
                                <div class="tv-summary-main">
                                    {view.last_round_summary.clone().map(|summary| view! {
                                        <RoundSummaryCard
                                            summary=summary
                                            players=view.players.clone()
                                            is_game_over=is_over
                                            winner_ids=view.winner_ids.clone()
                                        />
                                    })}
                                </div>
                                <aside class="tv-scoreboard-side panel-card">
                                    <div class="tv-section-label">
                                        {if is_over { "FINAL PODIUM" } else { "STANDINGS" }}
                                    </div>
                                    <ScoreboardList players=view.players.clone() winner_ids=view.winner_ids.clone() />
                                </aside>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <div class="tv-arena-grid tv-card-focus">
                                <div class="tv-table-main">
                                    <div class="tv-center-piles tv-turn-ring-wrap">
                                        <div class="tv-turn-arrows" aria-hidden="true"></div>
                                        <div class="tv-pile">
                                            <CardBack extra_class="card-tv" />
                                            <span class="tv-pile-label">{format!("DECK · {}", view.deck_count)}</span>
                                        </div>
                                        <div class="tv-pile">
                                            {if let Some(top) = view.discard_top {
                                                view! { <CardFace value=top extra_class="card-tv" /> }.into_any()
                                            } else {
                                                view! { <div class="empty-pile empty-pile-tv">"—"</div> }.into_any()
                                            }}
                                            <span class="tv-pile-label">{format!("DISCARD · {}", view.discard_count)}</span>
                                        </div>
                                        {view.drawn_discard_card.map(|val| view! {
                                            <div class="tv-pile tv-held-pill card-pop-anim">
                                                <CardFace value=val extra_class="card-tv-sm" />
                                                <span class="tv-pile-label">"PLACING"</span>
                                            </div>
                                        })}
                                    </div>

                                    <div class="tv-seats-grid">
                                        {view.players.iter().map(|p| {
                                            let is_active = p.id == view.active_player_id && view.phase == CaboPhase::Playing;
                                            let seat_cls = if is_active { "tv-seat active-spotlight" } else { "tv-seat" };
                                            let prof = room_players.iter().find(|rp| rp.id == p.id).map(|rp| rp.avatar_profile.clone());
                                            let color = prof.as_ref().map(|x| x.base_color.clone()).unwrap_or_else(|| p.avatar.clamped().color_hex.to_owned());
                                            let style = format!("--seat-color: {color};");
                                            view! {
                                                <div class=seat_cls style=style>
                                                    <div class="tv-seat-head">
                                                        <CharacterAvatar avatar=p.avatar profile=prof size_class="avatar-md" name_label=Some(p.name.clone()) />
                                                        <div class="tv-seat-meta">
                                                            <div class="tv-seat-name">
                                                                {p.name.clone()}
                                                                {p.is_bot.then(|| view! { <span class="badge-bot">"BOT"</span> })}
                                                                {p.called_cabo.then(|| view! { <span class="badge-cabo">"CABO"</span> })}
                                                            </div>
                                                            <div class="tv-seat-score">{format!("{} pts", p.total_score)}</div>
                                                        </div>
                                                    </div>
                                                    <div class="tv-seat-cards">
                                                        {p.cards.iter().enumerate().map(|(i, slot)| {
                                                            let tag = format!("#{}", i + 1);
                                                            if let (true, Some(val)) = (slot.face_up, slot.value) {
                                                                view! { <CardFace value=val extra_class="card-tv-sm card-pop-anim" slot_label=Some(tag) /> }.into_any()
                                                            } else {
                                                                view! { <CardBack extra_class="card-tv-sm" slot_label=Some(tag) /> }.into_any()
                                                            }
                                                        }).collect_view()}
                                                    </div>
                                                </div>
                                            }
                                        }).collect_view()}
                                    </div>
                                    <div class="tv-mini-rules tv-bottom-rules">
                                        <RulesSummaryChips rules=active_rules />
                                    </div>
                                </div>
                            </div>
                        }.into_any()
                    }}
                </section>
            }.into_any()
        }}
    }
}
