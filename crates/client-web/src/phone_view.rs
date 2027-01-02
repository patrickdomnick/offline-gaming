use crate::components::{
    CardBack, CardFace, CharacterAvatar, CharacterCustomizer, ConnectionBadge, EventTicker,
    GlobalSettingsModal, MuteButton, OfflineWifiTip, PrivateRevealModal, RoundSummaryCard,
    RuleEditor, RulesSummaryChips, ScoreboardList, SettingsButton, VisualPackManager, ability_hint,
    ability_name,
};
use crate::games::render_game_phone;
use crate::packs::{apply_pack_theme, has_custom_title, localized_title};
use crate::state::{AppState, clear_stored_token};
use game_cabo::{CaboAction, CaboPhase, CardAbility, TurnStage, card_ability};
use leptos::prelude::*;
use platform_core::{ClientMsg, PlayerId, RoomStatus, SfxCue};

fn game_emblem(game_id: &str) -> &'static str {
    match game_id {
        "cabo" => "🂡",
        "uno" => "🎨",
        "flip7" => "7️⃣",
        "flip7-vengeance" => "🔥",
        "nope" => "🛑",
        "skyjo" => "🌤",
        "exploding-kittens" => "💣",
        "wizard" => "🧙",
        _ => "🎴",
    }
}

fn set_document_game_theme(game_id: Option<&str>) {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PhoneMode {
    Join,
    Lobby,
    Table,
    LoadingTable,
}

#[component]
pub fn PhoneView() -> impl IntoView {
    let state = expect_context::<AppState>();

    // Apply active Visual Pack theme & per-game design language reactively.
    Effect::new(move |_| {
        let gid = state.room.get().and_then(|r| r.selected_game_id);
        set_document_game_theme(gid.as_deref());
        let pack = state.active_pack();
        apply_pack_theme(pack.as_ref());
    });

    let mode = Memo::new(move |_| {
        if !state.joined.get() {
            return PhoneMode::Join;
        }
        let Some(room) = state.room.get() else {
            return PhoneMode::Join;
        };
        match room.status {
            RoomStatus::Lobby => PhoneMode::Lobby,
            RoomStatus::Playing | RoomStatus::GameOver => {
                let Some(selected_id) = room.selected_game_id.as_deref() else {
                    return PhoneMode::Lobby;
                };
                if selected_id == game_cabo::GAME_ID {
                    if state.cabo_player_view.get().is_some() {
                        PhoneMode::Table
                    } else {
                        PhoneMode::LoadingTable
                    }
                } else if state
                    .active_game_state
                    .get()
                    .is_some_and(|(gid, _)| gid == selected_id)
                {
                    PhoneMode::Table
                } else {
                    PhoneMode::LoadingTable
                }
            }
        }
    });

    view! {
        <div class=move || if state.reduced_motion.get() { "phone-shell reduced-motion" } else { "phone-shell" }>
            {move || state.last_error.get().map(|err| view! {
                <div class="error-toast" role="alert" data-testid="error-toast">
                    <span>{err}</span>
                    <button
                        type="button"
                        class="toast-close"
                        aria-label="Dismiss error"
                        on:click=move |_| state.last_error.set(None)
                    >"×"</button>
                </div>
            })}

            {move || match mode.get() {
                PhoneMode::Join => view! { <JoinScreen /> }.into_any(),
                PhoneMode::Lobby => view! { <LobbyScreen /> }.into_any(),
                PhoneMode::Table => view! {
                    {move || {
                        let selected_id = state
                            .room
                            .get()
                            .and_then(|r| r.selected_game_id)
                            .unwrap_or_default();
                        if selected_id == game_cabo::GAME_ID {
                            view! { <CaboTableView /> }.into_any()
                        } else if let Some((gid, view_json)) = state.active_game_state.get()
                            && gid == selected_id
                        {
                            render_game_phone(state, &gid, view_json)
                        } else {
                            view! {
                                <div class="panel-card loading-panel">
                                    <div class="hero-kicker">"OFFLINE ARENA"</div>
                                    <h2>"Setting up table…"</h2>
                                    <ConnectionBadge />
                                </div>
                            }.into_any()
                        }
                    }}
                }.into_any(),
                PhoneMode::LoadingTable => view! {
                    <div class="panel-card loading-panel">
                        <div class="hero-kicker">"OFFLINE ARENA"</div>
                        <h2>"Setting up table…"</h2>
                        <ConnectionBadge />
                    </div>
                }.into_any(),
            }}

            {move || state.private_reveal.get().map(|reveal| view! {
                <PrivateRevealModal reveal=reveal />
            })}
            <GlobalSettingsModal />
        </div>
    }
}

#[component]
fn JoinScreen() -> impl IntoView {
    let state = expect_context::<AppState>();
    let reconnecting = move || {
        !state.joined.get() && (state.auto_resuming.get() || state.pending_join.get().is_some())
    };

    let on_submit = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        state.join_as_player(
            state.draft_name.get_untracked(),
            state.draft_avatar.get_untracked(),
        );
    };

    view! {
        <section class="join-screen">
            <div class="top-utility-bar">
                <ConnectionBadge />
                <div class="header-actions">
                    <SettingsButton />
                    <MuteButton />
                </div>
            </div>

            <div class="studio-hero">
                <div class="hero-kicker">"LOCAL PARTY STUDIO"</div>
                <h1 class="hero-title">"OFFLINE ARENA"</h1>
                <div class="hero-pill">"8 PARTY GAMES · 100% OFFLINE"</div>
            </div>

            {move || reconnecting().then(|| view! {
                <div class="panel-card reconnect-banner">
                    <div class="reconnect-title">"Reconnecting to your seat…"</div>
                    <p class="muted-text">"Restoring your session automatically."</p>
                    <button
                        type="button"
                        class="btn btn-secondary btn-sm"
                        on:click=move |_| {
                            clear_stored_token();
                            state.session_token.set(None);
                            state.auto_resuming.set(false);
                            state.pending_join.set(None);
                        }
                    >"Join as someone else"</button>
                </div>
            })}

            <form class="panel-card join-form" on:submit=on_submit>
                <label class="field-label" for="player-name-input">"Your Nickname"</label>
                <input
                    id="player-name-input"
                    type="text"
                    class="text-input"
                    data-testid="name-input"
                    maxlength="18"
                    autocomplete="off"
                    placeholder="e.g. Alex"
                    prop:value=move || state.draft_name.get()
                    on:input=move |ev| state.draft_name.set(event_target_value(&ev))
                />

                <div class="field-label">"Customize Your Character"</div>
                <CharacterCustomizer compact=false />

                <button type="submit" class="btn btn-primary btn-lg join-submit" data-testid="join-btn">
                    "JOIN STAGE"
                </button>

                <OfflineWifiTip />
            </form>
        </section>
    }
}

#[component]
fn LobbyScreen() -> impl IntoView {
    let state = expect_context::<AppState>();
    let is_host = Memo::new(move |_| state.is_host());
    let is_spectator = Memo::new(move |_| state.is_spectator());
    let my_id = move || state.player_id.get();

    let save_preset_name = RwSignal::new(String::new());
    let show_profile_edit = RwSignal::new(false);
    let packs_expanded = RwSignal::new(false);
    let combine_source = RwSignal::new(Option::<PlayerId>::None);

    let rules_signal =
        Signal::derive(move || state.room.get().map(|r| r.active_rules).unwrap_or_default());
    let selected_game_opt =
        Signal::derive(move || state.room.get().and_then(|r| r.selected_game_id));
    let selected_game_id = Signal::derive(move || selected_game_opt.get().unwrap_or_default());
    let active_descriptor = Memo::new(move |_| state.active_game_descriptor());
    let min_players = move || active_descriptor.get().map(|d| d.min_players).unwrap_or(2);
    let max_players = move || active_descriptor.get().map(|d| d.max_players).unwrap_or(8);
    let max_seats = move || state.room.get().map(|r| r.max_seats).unwrap_or(8);
    let player_count = move || state.room.get().map(|r| r.players.len()).unwrap_or(0);
    let can_start = move || {
        selected_game_opt.get().is_some()
            && player_count() >= min_players()
            && player_count() <= max_players()
    };
    let room_code = move || {
        state
            .room
            .get()
            .map(|r| r.room_code.as_str().to_owned())
            .unwrap_or_default()
    };
    let active_preset_id = move || state.room.get().and_then(|r| r.active_preset_id);
    let active_game_title = move || {
        let Some(gid) = selected_game_opt.get() else {
            return ("Waiting for Host to pick a game".to_owned(), false);
        };
        let fallback = active_descriptor
            .get()
            .map(|d| d.name)
            .unwrap_or_else(|| gid.to_uppercase());
        let pack = state.active_pack_for(&gid);
        (
            localized_title(pack.as_ref(), &fallback),
            has_custom_title(pack.as_ref()),
        )
    };

    view! {
        <section class="lobby-screen">
            <header class="phone-header">
                <div class="header-brand">
                    <span class="mini-logo">"OFFLINE ARENA"</span>
                    <span class="room-code-pill" data-testid="room-code">{move || format!("ROOM {}", room_code())}</span>
                </div>
                <div class="header-actions">
                    <ConnectionBadge />
                    <SettingsButton />
                    <MuteButton />
                </div>
            </header>

            {move || is_spectator.get().then(|| view! {
                <div class="spectator-banner" data-testid="spectator-badge">
                    "SPECTATING — you'll join next game!"
                </div>
            })}

            <div class="panel-card">
                <div class="section-head">
                    <h2>{move || format!("Players ({}/{})", player_count(), max_seats())}</h2>
                    <button
                        type="button"
                        class="btn btn-ghost btn-xs"
                        data-testid="toggle-profile-btn"
                        on:click=move |_| show_profile_edit.update(|v| *v = !*v)
                    >"Edit Me"</button>
                </div>
                <div class="room-cap-note">
                    {move || if selected_game_opt.get().is_some() {
                        format!("Selected game supports {}–{} players.", min_players(), max_players())
                    } else {
                        "Pick a game below to set player limits and rules.".to_owned()
                    }}
                </div>

                {move || show_profile_edit.get().then(|| view! {
                    <div class="inline-profile-edit">
                        <input
                            type="text"
                            class="text-input text-input-sm"
                            maxlength="18"
                            prop:value=move || state.draft_name.get()
                            on:input=move |ev| state.draft_name.set(event_target_value(&ev))
                        />
                        <CharacterCustomizer compact=false />
                        <button
                            type="button"
                            class="btn btn-secondary btn-sm"
                            data-testid="update-profile-btn"
                            on:click=move |_| {
                                let name = state.draft_name.get_untracked().trim().to_owned();
                                if !name.is_empty() {
                                    let av = state.draft_avatar.get_untracked();
                                    let prof = state.draft_avatar_profile.get_untracked().sanitized(av);
                                    state.send(ClientMsg::UpdateProfile {
                                        name,
                                        avatar: av,
                                        avatar_profile: Some(prof),
                                    });
                                    show_profile_edit.set(false);
                                }
                            }
                        >"Save Profile"</button>
                    </div>
                })}

                <div class="roster-list" data-testid="player-roster">
                    {move || {
                        let players = state.room.get().map(|r| r.players).unwrap_or_default();
                        let total_players = players.len();
                        let me_now = my_id();
                        let combine_src = combine_source.get();
                        players.into_iter().map(|p| {
                            let pid_host = p.id.clone();
                            let pid_kick = p.id.clone();
                            let pid_rm = p.id.clone();
                            let pid_comb_start = p.id.clone();
                            let pid_comb_target = p.id.clone();
                            let is_me = me_now.as_ref() == Some(&p.id);
                            let is_combine_src = combine_src.as_ref() == Some(&p.id);
                            let row_test = format!("player-row-{}", p.id.as_str());
                            let host_btn_test = format!("make-host-btn-{}", p.id.as_str());
                            let kick_btn_test = format!("kick-btn-{}", p.id.as_str());
                            let rm_bot_test = format!("remove-bot-btn-{}", p.id.as_str());
                            let combine_btn_test = format!("combine-btn-{}", p.id.as_str());
                            let row_cls = if is_combine_src {
                                "roster-row is-combine-source"
                            } else if is_me {
                                "roster-row is-me"
                            } else {
                                "roster-row"
                            };
                            let show_controls = is_host.get() && (!is_me || total_players >= 2);
                            view! {
                                <div class=row_cls data-testid=row_test>
                                    <CharacterAvatar avatar=p.avatar profile=Some(p.avatar_profile.clone()) size_class="avatar-sm" name_label=Some(p.name.clone()) />
                                    <div class="roster-info">
                                        <div class="roster-name">
                                            {p.name.clone()}
                                            {is_me.then(|| view! { <span class="badge-you">"YOU"</span> })}
                                            {p.is_host.then(|| view! { <span class="badge-host">"HOST"</span> })}
                                            {p.is_bot.then(|| view! { <span class="badge-bot">"BOT"</span> })}
                                            {(!p.connected && !p.is_bot).then(|| view! { <span class="badge-offline">"OFFLINE"</span> })}
                                        </div>
                                    </div>
                                    {show_controls.then(|| view! {
                                        <div class="roster-controls">
                                            {(total_players >= 2).then(|| {
                                                if is_combine_src {
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class="chip-btn"
                                                            data-testid=combine_btn_test.clone()
                                                            on:click=move |_| combine_source.set(None)
                                                        >"Cancel"</button>
                                                    }.into_any()
                                                } else if let Some(src_id) = combine_src.clone() {
                                                    let primary_id = pid_comb_target.clone();
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class="chip-btn"
                                                            data-testid=combine_btn_test.clone()
                                                            on:click=move |_| {
                                                                state.send(ClientMsg::CombinePlayers {
                                                                    primary_player_id: primary_id.clone(),
                                                                    secondary_player_id: src_id.clone(),
                                                                });
                                                                combine_source.set(None);
                                                            }
                                                        >"Merge Here"</button>
                                                    }.into_any()
                                                } else {
                                                    let start_id = pid_comb_start.clone();
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class="chip-btn"
                                                            data-testid=combine_btn_test.clone()
                                                            on:click=move |_| combine_source.set(Some(start_id.clone()))
                                                        >"Combine"</button>
                                                    }.into_any()
                                                }
                                            })}
                                            {(!is_me && !p.is_bot).then(|| {
                                                let target = pid_host.clone();
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="chip-btn"
                                                        data-testid=host_btn_test.clone()
                                                        on:click=move |_| state.send(ClientMsg::TransferHost {
                                                            target_player_id: target.clone(),
                                                        })
                                                    >"Host"</button>
                                                }
                                            })}
                                            {(!is_me).then(|| {
                                                if p.is_bot {
                                                    let bot_id = pid_rm.clone();
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class="chip-btn chip-danger"
                                                            data-testid=rm_bot_test.clone()
                                                            on:click=move |_| state.send(ClientMsg::RemoveBot {
                                                                bot_id: bot_id.clone(),
                                                            })
                                                        >"Remove"</button>
                                                    }.into_any()
                                                } else {
                                                    let target = pid_kick.clone();
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class="chip-btn chip-danger"
                                                            data-testid=kick_btn_test.clone()
                                                            on:click=move |_| state.send(ClientMsg::KickPlayer {
                                                                target_player_id: target.clone(),
                                                            })
                                                        >"Kick"</button>
                                                    }.into_any()
                                                }
                                            })}
                                        </div>
                                    })}
                                </div>
                            }
                        }).collect_view()
                    }}
                </div>

                {move || {
                    let specs = state.room.get().map(|r| r.spectators).unwrap_or_default();
                    (!specs.is_empty()).then(|| view! {
                        <div class="spectator-strip" data-testid="lobby-spectators-list">
                            <span class="spec-label">{format!("Spectators ({}): ", specs.len())}</span>
                            {specs.into_iter().map(|s| s.name).collect::<Vec<_>>().join(", ")}
                        </div>
                    })
                }}

                {move || (is_host.get() && !is_spectator.get()).then(|| {
                    let is_full = move || player_count() >= max_players();
                    view! {
                        <div class="bot-actions">
                            <button
                                type="button"
                                class="btn btn-secondary btn-sm"
                                data-testid="add-bot-btn"
                                disabled=is_full
                                on:click=move |_| {
                                    state.play_cue(SfxCue::ButtonTap);
                                    state.send(ClientMsg::AddBot { name: None });
                                }
                            >"+ Add Bot"</button>
                        </div>
                    }
                })}
            </div>

            {move || if is_host.get() && !is_spectator.get() {
                view! {
                    <div class="host-panel">
                        <div class="panel-card">
                            <div class="section-head">
                                <h2>{move || if selected_game_opt.get().is_some() { "Selected Game" } else { "Choose a Game" }}</h2>
                                {move || selected_game_opt.get().is_some().then(|| view! {
                                    <button
                                        type="button"
                                        class="btn btn-ghost btn-xs"
                                        data-testid="change-game-btn"
                                        on:click=move |_| {
                                            state.play_cue(SfxCue::ButtonTap);
                                            state.send_clear_selected_game();
                                        }
                                    >"← Change Game"</button>
                                })}
                            </div>
                            <div class="game-selector-grid" data-testid="game-selector-grid">
                                {move || {
                                    let current_gid = selected_game_opt.get();
                                    state.game_catalog.get().into_iter().map(|desc| {
                                        let gid = desc.id.clone();
                                        let gid_send = gid.clone();
                                        let is_active = current_gid.as_deref() == Some(gid.as_str());
                                        let test_id = format!("game-select-{gid}");
                                        let pack = state.active_pack_for(&gid);
                                        let title = localized_title(pack.as_ref(), &desc.name);
                                        let has_custom = has_custom_title(pack.as_ref());
                                        let cls = if is_active { "game-tile active" } else { "game-tile" };
                                        let cap = format!("{}–{} PLAYERS", desc.min_players, desc.max_players);
                                        let emblem = game_emblem(&gid);
                                        view! {
                                            <button
                                                type="button"
                                                class=cls
                                                data-game-card=gid.clone()
                                                data-testid=test_id
                                                on:click=move |_| {
                                                    state.play_cue(SfxCue::ButtonTap);
                                                    state.send(ClientMsg::SelectGame {
                                                        game_id: gid_send.clone(),
                                                    });
                                                }
                                            >
                                                <div class="game-tile-top">
                                                    <span class="game-tile-emblem" aria-hidden="true">{emblem}</span>
                                                    <span class="game-tile-tag">{cap}</span>
                                                </div>
                                                <div
                                                    class="game-tile-name"
                                                    data-testid=if is_active && has_custom { Some("pack-custom-title") } else { None }
                                                >{title}</div>
                                                <div class="game-tile-desc">{desc.tagline}</div>
                                            </button>
                                        }
                                    }).collect_view()
                                }}
                            </div>
                        </div>

                        <Show when=move || selected_game_opt.get().is_some()>
                            <div class="panel-card" data-testid="house-rules-panel">
                                <div class="section-head">
                                    <h2>{move || format!("{} House Rules", active_game_title().0)}</h2>
                                </div>

                                <label class="field-label" for="preset-select">"Rule Preset"</label>
                                <select
                                    id="preset-select"
                                    class="select-input"
                                    data-testid="preset-select"
                                    prop:value=move || active_preset_id().unwrap_or_default()
                                    on:change=move |ev| {
                                        let val = event_target_value(&ev);
                                        if !val.is_empty() {
                                            state.send(ClientMsg::ApplyPreset { preset_id: val });
                                        }
                                    }
                                >
                                    <option value="">"Custom / Unsaved"</option>
                                    {move || {
                                        let gid = selected_game_id.get();
                                        state.presets.get().into_iter().filter(|pr| pr.game_id == gid).map(|pr| {
                                            let label = if pr.built_in {
                                                pr.name.clone()
                                            } else {
                                                format!("★ {}", pr.name)
                                            };
                                            view! {
                                                <option value=pr.id>{label}</option>
                                            }
                                        }).collect_view()
                                    }}
                                </select>

                                <div class="preset-chips">
                                    {move || {
                                        let gid = selected_game_id.get();
                                        state.presets.get().into_iter().filter(|pr| pr.game_id == gid).map(|pr| {
                                            let pr_id = pr.id.clone();
                                            let pr_id_del = pr.id.clone();
                                            let chip_test = format!("preset-chip-{}", pr.id);
                                            let del_test = format!("delete-preset-btn-{}", pr.id);
                                            let chip_active = move || active_preset_id().as_deref() == Some(pr.id.as_str());
                                            view! {
                                                <div class=move || if chip_active() { "preset-chip-wrap active" } else { "preset-chip-wrap" }>
                                                    <button
                                                        type="button"
                                                        class="preset-chip-btn"
                                                        data-testid=chip_test
                                                        on:click=move |_| state.send(ClientMsg::ApplyPreset {
                                                            preset_id: pr_id.clone(),
                                                        })
                                                    >{pr.name.clone()}</button>
                                                    {(!pr.built_in).then(|| view! {
                                                        <button
                                                            type="button"
                                                            class="preset-del-btn"
                                                            data-testid=del_test
                                                            title="Delete custom preset"
                                                            on:click=move |_| state.send(ClientMsg::DeletePreset {
                                                                preset_id: pr_id_del.clone(),
                                                            })
                                                        >"×"</button>
                                                    })}
                                                </div>
                                            }
                                        }).collect_view()
                                    }}
                                </div>

                                <div class="save-preset-row">
                                    <input
                                        type="text"
                                        class="text-input text-input-sm"
                                        data-testid="save-preset-name"
                                        maxlength="32"
                                        placeholder="Name custom preset…"
                                        prop:value=move || save_preset_name.get()
                                        on:input=move |ev| save_preset_name.set(event_target_value(&ev))
                                    />
                                    <button
                                        type="button"
                                        class="btn btn-secondary btn-sm"
                                        data-testid="save-preset-btn"
                                        disabled=move || save_preset_name.get().trim().is_empty()
                                        on:click=move |_| {
                                            let name = save_preset_name.get_untracked().trim().to_owned();
                                            if !name.is_empty() {
                                                state.send(ClientMsg::SavePreset {
                                                    name,
                                                    description: "Custom house rules".to_owned(),
                                                });
                                                save_preset_name.set(String::new());
                                            }
                                        }
                                    >"Save Preset"</button>
                                </div>

                                {move || active_descriptor.get().map(|desc| view! {
                                    <RuleEditor descriptor=desc rules=rules_signal />
                                })}
                            </div>

                            <div class="sticky-cta">
                                <button
                                    type="button"
                                    class="btn btn-primary btn-xl"
                                    data-testid="start-game-btn"
                                    disabled=move || !can_start()
                                    on:click=move |_| {
                                        state.play_cue(SfxCue::ButtonTap);
                                        state.send(ClientMsg::StartGame);
                                    }
                                >
                                    {move || if can_start() {
                                        format!("START {}", active_game_title().0.to_uppercase())
                                    } else {
                                        format!("NEED {}+ PLAYERS", min_players())
                                    }}
                                </button>
                            </div>
                        </Show>

                        <div class="packs-accordion" data-testid="visual-packs-accordion">
                            <button
                                type="button"
                                class="accordion-toggle"
                                data-testid="visual-packs-toggle"
                                aria-expanded=move || if packs_expanded.get() { "true" } else { "false" }
                                on:click=move |_| {
                                    state.play_cue(SfxCue::ButtonTap);
                                    packs_expanded.update(|v| *v = !*v);
                                }
                            >
                                <span>"Visual Packs & Mods"</span>
                                <span class="accordion-chevron">{move || if packs_expanded.get() { "▲" } else { "▼" }}</span>
                            </button>
                            <Show when=move || packs_expanded.get()>
                                <VisualPackManager selected_game_id=selected_game_id />
                            </Show>
                        </div>
                    </div>
                }.into_any()
            } else {
                view! {
                    <div class="panel-card waiting-card">
                        <div class="waiting-eyebrow">"UP NEXT"</div>
                        <h2 data-testid=move || if active_game_title().1 { Some("pack-custom-title") } else { None }>
                            {move || active_game_title().0}
                        </h2>
                        {move || selected_game_opt.get().is_some().then(|| view! {
                            <RulesSummaryChips rules=rules_signal.get() />
                        })}
                        <p class="waiting-note">"Waiting for the Host to choose and start the match…"</p>
                    </div>
                }.into_any()
            }}

            <OfflineWifiTip />
        </section>
    }
}

#[component]
fn CaboTableView() -> impl IntoView {
    let state = expect_context::<AppState>();
    let scoreboard_open = RwSignal::new(false);
    let selected_own_slots = RwSignal::new(Vec::<usize>::new());
    let selected_target = RwSignal::new(Option::<(PlayerId, usize)>::None);
    let peeked_this_round = RwSignal::new(Vec::<usize>::new());
    let last_reset_key = RwSignal::new(Option::<(u16, CaboPhase, TurnStage, PlayerId)>::None);

    // Clear transient slot selections whenever turn, stage, phase, or round changes.
    Effect::new(move |_| {
        let Some(v) = state.cabo_player_view.get() else {
            return;
        };
        let key = (v.round_number, v.phase, v.turn_stage, v.active_player_id);
        let prev = last_reset_key.get_untracked();
        if prev.as_ref() != Some(&key) {
            let clear_peeks = match prev {
                Some((prev_round, prev_phase, _, _)) => {
                    key.1 != CaboPhase::InitialPeek
                        || key.0 != prev_round
                        || prev_phase != CaboPhase::InitialPeek
                }
                None => false,
            };
            last_reset_key.set(Some(key));
            selected_own_slots.set(Vec::new());
            selected_target.set(None);
            if clear_peeks {
                peeked_this_round.set(Vec::new());
            }
        }
    });

    view! {
        {move || {
            let Some(view) = state.cabo_player_view.get() else {
                return view! { <div class="panel-card loading-panel">"Loading CABO…"</div> }.into_any();
            };
            let room_code = state
                .room
                .get()
                .map(|r| r.room_code.as_str().to_owned())
                .unwrap_or_default();

            let is_spectator = state.is_spectator();
            let is_host = state.is_host();
            let my_id = state.player_id.get();
            let is_my_turn = !is_spectator
                && my_id.as_ref() == Some(&view.active_player_id)
                && view.phase == CaboPhase::Playing;

            let active_player_name = view
                .players
                .iter()
                .find(|p| p.id == view.active_player_id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "Player".to_owned());

            let cabo_caller_name = view.cabo_caller_id.as_ref().and_then(|cid| {
                view.players
                    .iter()
                    .find(|p| &p.id == cid)
                    .map(|p| p.name.clone())
            });

            let my_table = my_id
                .as_ref()
                .and_then(|id| view.players.iter().find(|p| &p.id == id).cloned());
            let opponents: Vec<_> = view
                .players
                .iter()
                .filter(|p| my_id.as_ref() != Some(&p.id))
                .cloned()
                .collect();

            let can_select_own_exchange = is_my_turn
                && matches!(
                    view.turn_stage,
                    TurnStage::DecideDrawnCard | TurnStage::PlaceDiscardCard
                );
            let can_peek_own_ability = is_my_turn && view.turn_stage == TurnStage::AbilityPeekOwn;
            let can_spy_other = is_my_turn && view.turn_stage == TurnStage::AbilitySpyOther;
            let can_swap = is_my_turn && view.turn_stage == TurnStage::AbilitySwap;
            let is_initial_peek = !is_spectator && view.phase == CaboPhase::InitialPeek;

            let turn_label = match view.phase {
                CaboPhase::InitialPeek => "PEEK PHASE".to_owned(),
                CaboPhase::Playing => {
                    if is_my_turn {
                        "YOUR TURN".to_owned()
                    } else {
                        format!("{active_player_name}'s turn")
                    }
                }
                CaboPhase::RoundEnd => "ROUND OVER".to_owned(),
                CaboPhase::GameOver => "GAME OVER".to_owned(),
            };
            let turn_class = if is_my_turn && view.phase == CaboPhase::Playing {
                "turn-pill your-turn"
            } else {
                "turn-pill"
            };

            let drawn_card_opt = view.drawn_card;
            let discard_top = view.discard_top;
            let deck_count = view.deck_count;
            let cabo_already_called = view.cabo_caller_id.is_some();
            let phase = view.phase;
            let turn_stage = view.turn_stage;
            let viewer_ready = view.viewer_ready;
            let viewer_peeks_remaining = view.viewer_peeks_remaining;
            let active_name_for_prompt = active_player_name.clone();
            let pending_ab = view.pending_ability;
            let players_for_sb = view.players.clone();
            let winners_for_sb = view.winner_ids.clone();
            let players_for_summary = view.players.clone();
            let winners_for_summary = view.winner_ids.clone();

            view! {
                <section class="table-screen" data-testid="cabo-table">
                    <header class="phone-header table-header">
                        <div class="header-left-group">
                            <span class="round-chip">{format!("R{}", view.round_number)}</span>
                            {move || {
                                let pack = state.active_pack_for(game_cabo::GAME_ID);
                                has_custom_title(pack.as_ref()).then(|| view! {
                                    <span class="mini-game-title" data-testid="pack-custom-title">
                                        {localized_title(pack.as_ref(), "CABO")}
                                    </span>
                                })
                            }}
                            <span class=turn_class data-testid="turn-indicator">{turn_label}</span>
                        </div>
                        <div class="header-actions">
                            <button
                                type="button"
                                class="icon-btn scores-btn"
                                data-testid="scoreboard-toggle"
                                aria-label="Toggle scoreboard"
                                on:click=move |_| scoreboard_open.update(|v| *v = !*v)
                            >
                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" aria-hidden="true">
                                    <line x1="4" y1="6" x2="20" y2="6"/>
                                    <line x1="4" y1="12" x2="16" y2="12"/>
                                    <line x1="4" y1="18" x2="12" y2="18"/>
                                </svg>
                            </button>
                            <ConnectionBadge />
                            <MuteButton />
                        </div>
                    </header>

                    {is_spectator.then(|| view! {
                        <div class="spectator-banner" data-testid="spectator-badge">
                            {format!("SPECTATING ROOM {room_code} — you'll join next game!")}
                        </div>
                    })}

                    {cabo_caller_name.filter(|_| view.phase == CaboPhase::Playing).map(|cname| {
                        let left = view.turns_remaining_after_cabo.unwrap_or(0);
                        view! {
                            <div class="cabo-alert-banner" data-testid="cabo-warning-banner">
                                {format!("CABO CALLED by {cname}! {left} final turn(s) left")}
                            </div>
                        }
                    })}

                    {move || scoreboard_open.get().then(|| view! {
                        <div class="panel-card scoreboard-drawer" data-testid="scoreboard-drawer">
                            <div class="section-head">
                                <h3>"Scoreboard (Lowest Wins)"</h3>
                                <button type="button" class="chip-btn" on:click=move |_| scoreboard_open.set(false)>"Close"</button>
                            </div>
                            <ScoreboardList players=players_for_sb.clone() winner_ids=winners_for_sb.clone() />
                        </div>
                    })}

                    {if matches!(phase, CaboPhase::RoundEnd | CaboPhase::GameOver) {
                        let is_over = phase == CaboPhase::GameOver;
                        view! {
                            <div class="summary-overlay-flow">
                                {view.last_round_summary.clone().map(|summary| view! {
                                    <RoundSummaryCard
                                        summary=summary
                                        players=players_for_summary.clone()
                                        is_game_over=is_over
                                        winner_ids=winners_for_summary.clone()
                                    />
                                })}

                                <div class="panel-card">
                                    <h3 class="mini-head">"Standings (Lowest Wins)"</h3>
                                    <ScoreboardList players=view.players.clone() winner_ids=view.winner_ids.clone() />
                                </div>

                                {if is_host && !is_spectator {
                                    if is_over {
                                        view! {
                                            <button
                                                type="button"
                                                class="btn btn-primary btn-xl"
                                                data-testid="return-lobby-btn"
                                                on:click=move |_| state.send(ClientMsg::ReturnToLobby)
                                            >"BACK TO LOBBY"</button>
                                        }.into_any()
                                    } else {
                                        view! {
                                            <button
                                                type="button"
                                                class="btn btn-primary btn-xl"
                                                data-testid="next-round-btn"
                                                on:click=move |_| state.send(ClientMsg::NextRound)
                                            >"NEXT ROUND"</button>
                                        }.into_any()
                                    }
                                } else {
                                    view! {
                                        <div class="waiting-note">"Waiting for Host…"</div>
                                    }.into_any()
                                }}
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <div class="table-play-flow">
                                <div class="opponents-strip">
                                    {opponents.into_iter().map(|opp| {
                                        let opp_active = opp.id == view.active_player_id && phase == CaboPhase::Playing;
                                        let opp_id = opp.id.clone();
                                        let opp_cls = if opp_active { "opp-panel active-turn" } else { "opp-panel" };
                                        view! {
                                            <div class=opp_cls>
                                                <div class="opp-head">
                                                    <CharacterAvatar avatar=opp.avatar size_class="avatar-xs" name_label=Some(opp.name.clone()) />
                                                    <span class="opp-name">
                                                        {opp.name.clone()}
                                                        {opp.is_bot.then(|| view! { <span class="badge-bot-sm">"BOT"</span> })}
                                                    </span>
                                                    <span class="opp-score">{format!("{} pts", opp.total_score)}</span>
                                                </div>
                                                <div class="opp-cards">
                                                    {opp.cards.into_iter().enumerate().map(|(slot_idx, slot)| {
                                                        let target_id = opp_id.clone();
                                                        let target_id_chk = opp_id.clone();
                                                        let test_id = format!("opponent-card-{}-{slot_idx}", opp_id.as_str());
                                                        let selectable = can_spy_other || can_swap;
                                                        let is_selected = move || {
                                                            selected_target.get().as_ref() == Some(&(target_id_chk.clone(), slot_idx))
                                                        };
                                                        let slot_tag = format!("#{}", slot_idx + 1);
                                                        view! {
                                                            <button
                                                                type="button"
                                                                class=move || {
                                                                    let mut c = "card-slot-btn opp-slot-btn".to_owned();
                                                                    if selectable { c.push_str(" selectable"); }
                                                                    if is_selected() { c.push_str(" selected"); }
                                                                    c
                                                                }
                                                                data-testid=test_id
                                                                disabled=!selectable
                                                                on:click=move |_| {
                                                                    if can_spy_other {
                                                                        state.send_cabo_action(CaboAction::UseSpyOther {
                                                                            target_player: target_id.clone(),
                                                                            slot_index: slot_idx,
                                                                        });
                                                                    } else if can_swap {
                                                                        selected_target.set(Some((target_id.clone(), slot_idx)));
                                                                        state.play_cue(SfxCue::ButtonTap);
                                                                    }
                                                                }
                                                            >
                                                                {if let (true, Some(val)) = (slot.face_up, slot.value) {
                                                                    view! { <CardFace value=val extra_class="card-xs" slot_label=Some(slot_tag) /> }.into_any()
                                                                } else {
                                                                    view! { <CardBack extra_class="card-xs" slot_label=Some(slot_tag) /> }.into_any()
                                                                }}
                                                            </button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>

                                <div class="center-table">
                                    <button
                                        type="button"
                                        class=if is_my_turn && turn_stage == TurnStage::ChooseAction { "pile-btn deck-btn action-glow" } else { "pile-btn deck-btn" }
                                        data-testid="draw-deck-btn"
                                        disabled=!(is_my_turn && turn_stage == TurnStage::ChooseAction)
                                        on:click=move |_| state.send_cabo_action(CaboAction::DrawDeck)
                                    >
                                        <CardBack extra_class="card-sm" />
                                        <span class="pile-label">{format!("DECK ({deck_count})")}</span>
                                    </button>

                                    <button
                                        type="button"
                                        class=if is_my_turn && turn_stage == TurnStage::ChooseAction && discard_top.is_some() { "pile-btn discard-btn action-glow" } else { "pile-btn discard-btn" }
                                        data-testid="discard-pile-btn"
                                        disabled=!(is_my_turn && turn_stage == TurnStage::ChooseAction && discard_top.is_some())
                                        on:click=move |_| state.send_cabo_action(CaboAction::DrawDiscard)
                                    >
                                        {if let Some(top) = discard_top {
                                            view! { <CardFace value=top extra_class="card-sm" /> }.into_any()
                                        } else {
                                            view! { <div class="empty-pile">"—"</div> }.into_any()
                                        }}
                                        <span class="pile-label">"DISCARD"</span>
                                    </button>
                                </div>

                                <EventTicker />

                                {drawn_card_opt.map(|drawn_val| {
                                    let is_deck_draw = turn_stage == TurnStage::DecideDrawnCard;
                                    let hint = if is_deck_draw { ability_hint(drawn_val) } else { None };
                                    view! {
                                        <div class="drawn-card-banner" data-testid="drawn-card-banner">
                                            <CardFace value=drawn_val extra_class="card-sm" />
                                            <div class="drawn-card-meta">
                                                <div class="drawn-card-kicker">
                                                    {if is_deck_draw { "DRAWN FROM DECK" } else { "FROM DISCARD (MUST KEEP)" }}
                                                </div>
                                                <div class="drawn-card-title">{format!("Card {drawn_val}")}</div>
                                                {hint.map(|h| view! { <div class="drawn-ability-hint">{h}</div> })}
                                            </div>
                                        </div>
                                    }
                                })}

                                <div class="my-hand-panel">
                                    <div class="stage-prompt-bar">
                                        <span class="stage-prompt-text">
                                            {move || {
                                                if is_spectator {
                                                    "Spectating live match".to_owned()
                                                } else {
                                                    match (phase, turn_stage) {
                                                        (CaboPhase::InitialPeek, _) => {
                                                            if viewer_ready {
                                                                "Ready! Waiting for other players…".to_owned()
                                                            } else if viewer_peeks_remaining > 0 {
                                                                format!("Tap {viewer_peeks_remaining} of your cards to peek")
                                                            } else {
                                                                "Tap 'I'm Ready!' to start the round".to_owned()
                                                            }
                                                        }
                                                        (CaboPhase::Playing, TurnStage::ChooseAction) if is_my_turn => {
                                                            "Draw from Deck, take Discard, or call CABO!".to_owned()
                                                        }
                                                        (CaboPhase::Playing, TurnStage::DecideDrawnCard) if is_my_turn => {
                                                            "Tap own card(s) to exchange, or Discard".to_owned()
                                                        }
                                                        (CaboPhase::Playing, TurnStage::PlaceDiscardCard) if is_my_turn => {
                                                            "Tap own card(s) to replace with Discard card".to_owned()
                                                        }
                                                        (CaboPhase::Playing, TurnStage::AbilityPeekOwn) if is_my_turn => {
                                                            "PEEK: Tap one of your cards (or Skip)".to_owned()
                                                        }
                                                        (CaboPhase::Playing, TurnStage::AbilitySpyOther) if is_my_turn => {
                                                            "SPY: Tap an opponent's card (or Skip)".to_owned()
                                                        }
                                                        (CaboPhase::Playing, TurnStage::AbilitySwap) if is_my_turn => {
                                                            if selected_own_slots.get().is_empty() {
                                                                "SWAP (1/2): Tap one of YOUR cards".to_owned()
                                                            } else if selected_target.get().is_none() {
                                                                "SWAP (2/2): Tap an OPPONENT'S card".to_owned()
                                                            } else {
                                                                "Tap Confirm Swap!".to_owned()
                                                            }
                                                        }
                                                        _ => format!("Waiting on {active_name_for_prompt}…"),
                                                    }
                                                }
                                            }}
                                        </span>
                                        {my_table.as_ref().map(|m| view! {
                                            <span class="my-score-chip">{format!("{} pts", m.total_score)}</span>
                                        })}
                                    </div>

                                    {my_table.map(|me| view! {
                                        <div class="own-cards-row">
                                            {me.cards.into_iter().enumerate().map(|(slot_idx, slot)| {
                                                let test_id = format!("own-card-{slot_idx}");
                                                let slot_tag = format!("#{}", slot_idx + 1);
                                                let can_tap_peek = is_initial_peek && !viewer_ready && viewer_peeks_remaining > 0;
                                                let clickable = can_tap_peek || can_select_own_exchange || can_peek_own_ability || can_swap;
                                                let is_selected = move || selected_own_slots.get().contains(&slot_idx);
                                                let already_peeked = move || is_initial_peek && peeked_this_round.get().contains(&slot_idx);
                                                view! {
                                                    <button
                                                        type="button"
                                                        class=move || {
                                                            let mut c = "card-slot-btn own-slot-btn".to_owned();
                                                            if clickable && !already_peeked() { c.push_str(" selectable"); }
                                                            if is_selected() { c.push_str(" selected"); }
                                                            if already_peeked() { c.push_str(" peeked"); }
                                                            c
                                                        }
                                                        data-testid=test_id
                                                        disabled=move || !(clickable && !already_peeked())
                                                        on:click=move |_| {
                                                            if can_tap_peek {
                                                                peeked_this_round.update(|v| {
                                                                    if !v.contains(&slot_idx) { v.push(slot_idx); }
                                                                });
                                                                state.send_cabo_action(CaboAction::InitialPeek { slot_index: slot_idx });
                                                            } else if can_peek_own_ability {
                                                                state.send_cabo_action(CaboAction::UsePeekOwn { slot_index: slot_idx });
                                                            } else if can_swap {
                                                                selected_own_slots.set(vec![slot_idx]);
                                                                state.send_presence(platform_core::PlayerPresence {
                                                                    activity: platform_core::PresenceActivity::HoldingCard,
                                                                    focused_card_index: Some(slot_idx),
                                                                    ..Default::default()
                                                                });
                                                                state.play_cue(SfxCue::ButtonTap);
                                                            } else if can_select_own_exchange {
                                                                selected_own_slots.update(|list| {
                                                                    if let Some(pos) = list.iter().position(|&i| i == slot_idx) {
                                                                        list.remove(pos);
                                                                    } else {
                                                                        list.push(slot_idx);
                                                                        list.sort_unstable();
                                                                    }
                                                                });
                                                                state.send_presence(platform_core::PlayerPresence {
                                                                    activity: platform_core::PresenceActivity::BrowsingHand,
                                                                    focused_card_index: Some(slot_idx),
                                                                    ..Default::default()
                                                                });
                                                                state.play_cue(SfxCue::ButtonTap);
                                                            }
                                                        }
                                                    >
                                                        {if let (true, Some(val)) = (slot.face_up, slot.value) {
                                                            view! { <CardFace value=val extra_class="card-md" slot_label=Some(slot_tag) /> }.into_any()
                                                        } else {
                                                            view! { <CardBack extra_class="card-md" slot_label=Some(slot_tag) /> }.into_any()
                                                        }}
                                                    </button>
                                                }
                                            }).collect_view()}
                                        </div>
                                    })}

                                    <div class="action-bar">
                                        {if is_initial_peek && !viewer_ready {
                                            let ready_enabled = viewer_peeks_remaining == 0;
                                            view! {
                                                <button
                                                    type="button"
                                                    class="btn btn-primary btn-lg action-full"
                                                    data-testid="confirm-ready-btn"
                                                    disabled=!ready_enabled
                                                    on:click=move |_| state.send_cabo_action(CaboAction::ConfirmReady)
                                                >
                                                    {if ready_enabled {
                                                        "I'M READY!".to_owned()
                                                    } else {
                                                        format!("PEEK {viewer_peeks_remaining} MORE CARD(S)")
                                                    }}
                                                </button>
                                            }.into_any()
                                        } else if is_my_turn && turn_stage == TurnStage::ChooseAction {
                                            view! {
                                                <div class="action-grid-3">
                                                    <button
                                                        type="button"
                                                        class="btn btn-primary btn-md"
                                                        data-testid="action-draw-deck"
                                                        on:click=move |_| state.send_cabo_action(CaboAction::DrawDeck)
                                                    >"Draw Deck"</button>
                                                    <button
                                                        type="button"
                                                        class="btn btn-secondary btn-md"
                                                        data-testid="action-take-discard"
                                                        disabled=discard_top.is_none()
                                                        on:click=move |_| state.send_cabo_action(CaboAction::DrawDiscard)
                                                    >"Take Discard"</button>
                                                    <button
                                                        type="button"
                                                        class="btn btn-cabo btn-md"
                                                        data-testid="call-cabo-btn"
                                                        disabled=cabo_already_called
                                                        on:click=move |_| state.send_cabo_action(CaboAction::CallCabo)
                                                    >"CALL CABO!"</button>
                                                </div>
                                            }.into_any()
                                        } else if is_my_turn && turn_stage == TurnStage::DecideDrawnCard {
                                            let ability_lbl = drawn_card_opt
                                                .and_then(card_ability)
                                                .map(|ab| format!("Discard & {}", ability_name(ab)))
                                                .unwrap_or_else(|| "Discard".to_owned());
                                            view! {
                                                <div class="action-grid-2">
                                                    <button
                                                        type="button"
                                                        class="btn btn-primary btn-md"
                                                        data-testid="exchange-selected-btn"
                                                        disabled=move || selected_own_slots.get().is_empty()
                                                        on:click=move |_| {
                                                            let slots = selected_own_slots.get_untracked();
                                                            if !slots.is_empty() {
                                                                state.send_cabo_action(CaboAction::ExchangeDrawn { slot_indices: slots });
                                                                selected_own_slots.set(Vec::new());
                                                            }
                                                        }
                                                    >
                                                        {move || {
                                                            let n = selected_own_slots.get().len();
                                                            if n == 0 {
                                                                "Select Card(s)".to_owned()
                                                            } else if n == 1 {
                                                                format!("Exchange #{}", selected_own_slots.get()[0] + 1)
                                                            } else {
                                                                format!("Exchange {n} Matching")
                                                            }
                                                        }}
                                                    </button>
                                                    <button
                                                        type="button"
                                                        class="btn btn-secondary btn-md"
                                                        data-testid="discard-drawn-btn"
                                                        on:click=move |_| {
                                                            selected_own_slots.set(Vec::new());
                                                            state.send_cabo_action(CaboAction::DiscardDrawn);
                                                        }
                                                    >{ability_lbl}</button>
                                                </div>
                                            }.into_any()
                                        } else if is_my_turn && turn_stage == TurnStage::PlaceDiscardCard {
                                            view! {
                                                <button
                                                    type="button"
                                                    class="btn btn-primary btn-lg action-full"
                                                    data-testid="exchange-selected-btn"
                                                    disabled=move || selected_own_slots.get().is_empty()
                                                    on:click=move |_| {
                                                        let slots = selected_own_slots.get_untracked();
                                                        if !slots.is_empty() {
                                                            state.send_cabo_action(CaboAction::ExchangeDiscard { slot_indices: slots });
                                                            selected_own_slots.set(Vec::new());
                                                        }
                                                    }
                                                >
                                                    {move || {
                                                        let n = selected_own_slots.get().len();
                                                        if n == 0 {
                                                            "Tap Own Card(s) to Swap".to_owned()
                                                        } else if n == 1 {
                                                            format!("Place on #{}", selected_own_slots.get()[0] + 1)
                                                        } else {
                                                            format!("Place on {n} Matching")
                                                        }
                                                    }}
                                                </button>
                                            }.into_any()
                                        } else if is_my_turn && matches!(turn_stage, TurnStage::AbilityPeekOwn | TurnStage::AbilitySpyOther | TurnStage::AbilitySwap) {
                                            let is_swap_stage = pending_ab == Some(CardAbility::Swap);
                                            view! {
                                                <div class="action-grid-2">
                                                    {is_swap_stage.then(|| view! {
                                                        <button
                                                            type="button"
                                                            class="btn btn-primary btn-md"
                                                            data-testid="confirm-swap-btn"
                                                            disabled=move || selected_own_slots.get().is_empty() || selected_target.get().is_none()
                                                            on:click=move |_| {
                                                                if let (Some(&own_slot), Some((target_player, target_slot))) = (
                                                                    selected_own_slots.get_untracked().first(),
                                                                    selected_target.get_untracked(),
                                                                ) {
                                                                    state.send_cabo_action(CaboAction::UseSwap {
                                                                        own_slot,
                                                                        target_player,
                                                                        target_slot,
                                                                    });
                                                                    selected_own_slots.set(Vec::new());
                                                                    selected_target.set(None);
                                                                }
                                                            }
                                                        >"Confirm Swap"</button>
                                                    })}
                                                    <button
                                                        type="button"
                                                        class=if is_swap_stage { "btn btn-secondary btn-md" } else { "btn btn-secondary btn-lg action-full" }
                                                        data-testid="skip-ability-btn"
                                                        on:click=move |_| {
                                                            selected_own_slots.set(Vec::new());
                                                            selected_target.set(None);
                                                            state.send_cabo_action(CaboAction::SkipAbility);
                                                        }
                                                    >"Skip Ability"</button>
                                                </div>
                                            }.into_any()
                                        } else {
                                            view! { <div class="action-idle-note">"Eyes sharp — remember your cards!"</div> }.into_any()
                                        }}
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
