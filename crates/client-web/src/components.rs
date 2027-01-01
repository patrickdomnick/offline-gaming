use crate::state::{AppState, ConnectionStatus};
use game_cabo::{CardAbility, PlayerTableView, RoundSummary, card_ability};
use leptos::prelude::*;
use platform_core::{
    AvatarId, ClientMsg, GameDescriptor, PlayerId, RuleFieldKind, RuleFieldSchema, RuleValue,
};
use std::collections::BTreeMap;

/// Maps a CABO card rank to CSS class, badge label, and inline ability kind.
pub fn card_style_info(value: u8) -> (&'static str, &'static str, &'static str) {
    match value {
        0 => ("card-tier-zero", "CROWN", "crown"),
        1..=6 => ("card-tier-low", "", ""),
        7 | 8 => ("card-tier-peek", "PEEK", "peek"),
        9 | 10 => ("card-tier-spy", "SPY", "spy"),
        11 | 12 => ("card-tier-swap", "SWAP", "swap"),
        13 => ("card-tier-kamikaze", "RISK 13", "skull"),
        _ => ("card-tier-low", "", ""),
    }
}

pub fn ability_name(ability: CardAbility) -> &'static str {
    match ability {
        CardAbility::PeekOwn => "PEEK",
        CardAbility::SpyOther => "SPY",
        CardAbility::Swap => "SWAP",
    }
}

pub fn ability_hint(value: u8) -> Option<&'static str> {
    card_ability(value).map(|ab| match ab {
        CardAbility::PeekOwn => "Discard to PEEK one of your cards",
        CardAbility::SpyOther => "Discard to SPY an opponent's card",
        CardAbility::Swap => "Discard to SWAP a card with an opponent",
    })
}

#[component]
pub fn AbilityIcon(kind: &'static str) -> impl IntoView {
    match kind {
        "crown" => view! {
            <svg class="card-icon" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
                <path d="M3 18h18l-1.5-9.5-4.8 4L12 5l-2.7 7.5-4.8-4L3 18zm1 2.5h16a1 1 0 0 0 0-2H4a1 1 0 0 0 0 2z"/>
            </svg>
        }
        .into_any(),
        "peek" => view! {
            <svg class="card-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d="M2 12s3.8-6.5 10-6.5S22 12 22 12s-3.8 6.5-10 6.5S2 12 2 12z"/>
                <circle cx="12" cy="12" r="3"/>
            </svg>
        }
        .into_any(),
        "spy" => view! {
            <svg class="card-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <circle cx="10.5" cy="10.5" r="6.5"/>
                <line x1="15.5" y1="15.5" x2="21" y2="21"/>
                <circle cx="10.5" cy="10.5" r="2"/>
            </svg>
        }
        .into_any(),
        "swap" => view! {
            <svg class="card-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d="M4 8h15l-3.5-3.5"/>
                <path d="M20 16H5l3.5 3.5"/>
            </svg>
        }
        .into_any(),
        "skull" => view! {
            <svg class="card-icon" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
                <path d="M12 2C7 2 3.5 5.6 3.5 10.2c0 2.7 1.3 5 3.5 6.4V20a1 1 0 0 0 1 1h2v-2.2h1.3V21h1.4v-2.2H14V21h2a1 1 0 0 0 1-1v-3.4c2.2-1.4 3.5-3.7 3.5-6.4C20.5 5.6 17 2 12 2zM8.5 12.2a1.9 1.9 0 1 1 0-3.8 1.9 1.9 0 0 1 0 3.8zm7 0a1.9 1.9 0 1 1 0-3.8 1.9 1.9 0 0 1 0 3.8z"/>
            </svg>
        }
        .into_any(),
        _ => view! { <span class="card-icon-empty"></span> }.into_any(),
    }
}

#[component]
pub fn AvatarChip(
    avatar: AvatarId,
    #[prop(default = "avatar-md")] size_class: &'static str,
) -> impl IntoView {
    let spec = avatar.clamped();
    let style = format!(
        "background: radial-gradient(circle at 30% 25%, #ffffff66 0%, {} 55%, {}cc 100%); box-shadow: 0 0 16px {}55;",
        spec.color_hex, spec.color_hex, spec.color_hex
    );
    view! {
        <span class=format!("avatar-chip {size_class}") style=style title=spec.label aria-label=spec.label>
            <span class="avatar-glyph">{spec.glyph}</span>
        </span>
    }
}

#[component]
pub fn CardFace(
    value: u8,
    #[prop(default = "")] extra_class: &'static str,
    #[prop(default = None)] slot_label: Option<String>,
) -> impl IntoView {
    let (tier_class, badge, icon_kind) = card_style_info(value);
    view! {
        <div class=format!("playing-card card-face {tier_class} {extra_class}")>
            <span class="card-corner card-corner-tl">{value}</span>
            <div class="card-center">
                <span class="card-rank">{value}</span>
                {if !icon_kind.is_empty() {
                    view! {
                        <div class="card-ability-row">
                            <AbilityIcon kind=icon_kind />
                            <span class="card-ability-label">{badge}</span>
                        </div>
                    }
                    .into_any()
                } else {
                    view! { <span class="card-clean-pip">"CABO"</span> }.into_any()
                }}
            </div>
            <span class="card-corner card-corner-br">{value}</span>
            {slot_label.map(|lbl| view! { <span class="card-slot-tag">{lbl}</span> })}
        </div>
    }
}

#[component]
pub fn CardBack(
    #[prop(default = "")] extra_class: &'static str,
    #[prop(default = None)] slot_label: Option<String>,
) -> impl IntoView {
    view! {
        <div class=format!("playing-card card-back {extra_class}")>
            <div class="card-back-pattern">
                <span class="card-back-diamond">"◆"</span>
            </div>
            {slot_label.map(|lbl| view! { <span class="card-slot-tag">{lbl}</span> })}
        </div>
    }
}

#[component]
pub fn ConnectionBadge() -> impl IntoView {
    let state = expect_context::<AppState>();
    let info = move || match state.connection.get() {
        ConnectionStatus::Connected => ("conn-ok", "LIVE"),
        ConnectionStatus::Connecting => ("conn-wait", "JOINING"),
        ConnectionStatus::Reconnecting => ("conn-warn", "RECONNECTING"),
    };
    view! {
        <span class=move || format!("conn-badge {}", info().0) data-testid="connection-status">
            <span class="conn-dot"></span>
            <span class="conn-text">{move || info().1}</span>
        </span>
    }
}

#[component]
pub fn MuteButton() -> impl IntoView {
    let state = expect_context::<AppState>();
    let is_muted = move || state.muted.get();
    view! {
        <button
            type="button"
            class=move || if is_muted() { "icon-btn muted" } else { "icon-btn" }
            data-testid="mute-toggle"
            aria-label=move || if is_muted() { "Unmute sound" } else { "Mute sound" }
            title=move || if is_muted() { "Sound Off" } else { "Sound On" }
            on:click=move |_| state.toggle_mute()
        >
            {move || if is_muted() {
                view! {
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                        <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/>
                        <line x1="22" y1="9" x2="16" y2="15"/>
                        <line x1="16" y1="9" x2="22" y2="15"/>
                    </svg>
                }.into_any()
            } else {
                view! {
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                        <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/>
                        <path d="M15.5 8.5a5 5 0 0 1 0 7"/>
                        <path d="M19 5a10 10 0 0 1 0 14"/>
                    </svg>
                }.into_any()
            }}
        </button>
    }
}

#[component]
pub fn OfflineWifiTip() -> impl IntoView {
    let open = RwSignal::new(false);
    view! {
        <div class="wifi-tip-wrap">
            <button
                type="button"
                class="wifi-tip-toggle"
                data-testid="wifi-tip-toggle"
                on:click=move |_| open.update(|v| *v = !*v)
            >
                <svg class="inline-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                    <path d="M5 12.6a10 10 0 0 1 14 0"/>
                    <path d="M8.5 16.2a5 5 0 0 1 7 0"/>
                    <circle cx="12" cy="19.5" r="1" fill="currentColor"/>
                </svg>
                <span>"Offline Wi-Fi tip"</span>
            </button>
            {move || open.get().then(|| view! {
                <p class="wifi-tip-body">
                    "No internet needed! If your phone warns that Wi-Fi has no internet, tap "
                    <strong>"Keep Wi-Fi"</strong>
                    " (or pause any active VPN / Private Relay)."
                </p>
            })}
        </div>
    }
}

#[component]
pub fn EventTicker() -> impl IntoView {
    let state = expect_context::<AppState>();
    let latest = move || state.events.get().first().cloned();
    view! {
        <div class="event-ticker" data-testid="event-ticker">
            <span class="event-dot"></span>
            <span class="event-text">
                {move || latest().map(|e| e.summary).unwrap_or_else(|| "Welcome to OFFLINE ARENA!".to_owned())}
            </span>
        </div>
    }
}

fn is_field_visible(field: &RuleFieldSchema, rules: &BTreeMap<String, RuleValue>) -> bool {
    let Some(cond) = &field.visible_when else {
        return true;
    };
    rules.get(&cond.key) == Some(&cond.equals)
}

#[component]
pub fn RuleEditor(
    descriptor: GameDescriptor,
    rules: Signal<BTreeMap<String, RuleValue>>,
) -> impl IntoView {
    let state = expect_context::<AppState>();

    let update_rule = move |key: String, value: RuleValue| {
        let mut next = rules.get_untracked();
        next.insert(key, value);
        state.send(ClientMsg::UpdateRules { rules: next });
    };

    view! {
        <div class="rule-editor" data-testid="rule-editor">
            {descriptor.rule_schema.into_iter().map(|field| {
                let field_for_vis = field.clone();
                let key = field.key.clone();
                let label = field.label.clone();
                let description = field.description.clone();
                let kind = field.kind.clone();
                view! {
                    <Show when=move || is_field_visible(&field_for_vis, &rules.get())>
                        <div class="rule-row" data-testid=format!("rule-row-{}", key)>
                            <div class="rule-meta">
                                <div class="rule-label">{label.clone()}</div>
                                <div class="rule-desc">{description.clone()}</div>
                            </div>
                            <div class="rule-control">
                                {match kind.clone() {
                                    RuleFieldKind::Int { min, max, step } => {
                                        let key_dec = key.clone();
                                        let key_inc = key.clone();
                                        let key_inp = key.clone();
                                        let key_val = key.clone();
                                        let step_val = step.max(1);
                                        let current = Memo::new(move |_| {
                                            rules
                                                .get()
                                                .get(&key_val)
                                                .and_then(RuleValue::as_i64)
                                                .unwrap_or(min)
                                        });
                                        let key_dec_id = format!("rule-{}-dec", key);
                                        let key_inc_id = format!("rule-{}-inc", key);
                                        let key_inp_id = format!("rule-{}-input", key);
                                        let is_min = move || current.get() <= min;
                                        let is_max = move || current.get() >= max;
                                        view! {
                                            <div class="stepper">
                                                <button
                                                    type="button"
                                                    class="stepper-btn"
                                                    data-testid=key_dec_id
                                                    disabled=is_min
                                                    on:click=move |_| {
                                                        let next = (current.get_untracked() - step_val).max(min);
                                                        update_rule(key_dec.clone(), RuleValue::Int(next));
                                                    }
                                                >"−"</button>
                                                <input
                                                    type="number"
                                                    class="stepper-input"
                                                    data-testid=key_inp_id
                                                    min=min.to_string()
                                                    max=max.to_string()
                                                    step=step_val.to_string()
                                                    prop:value=move || current.get().to_string()
                                                    on:change=move |ev| {
                                                        let raw = event_target_value(&ev);
                                                        if let Ok(parsed) = raw.parse::<i64>() {
                                                            let clamped = parsed.clamp(min, max);
                                                            let snapped = min + ((clamped - min) / step_val) * step_val;
                                                            update_rule(key_inp.clone(), RuleValue::Int(snapped.clamp(min, max)));
                                                        }
                                                    }
                                                />
                                                <button
                                                    type="button"
                                                    class="stepper-btn"
                                                    data-testid=key_inc_id
                                                    disabled=is_max
                                                    on:click=move |_| {
                                                        let next = (current.get_untracked() + step_val).min(max);
                                                        update_rule(key_inc.clone(), RuleValue::Int(next));
                                                    }
                                                >"+"</button>
                                            </div>
                                        }.into_any()
                                    }
                                    RuleFieldKind::Bool => {
                                        let key_val = key.clone();
                                        let key_tog = key.clone();
                                        let test_id = format!("rule-{}-toggle", key);
                                        let is_on = Memo::new(move |_| {
                                            rules
                                                .get()
                                                .get(&key_val)
                                                .and_then(RuleValue::as_bool)
                                                .unwrap_or(false)
                                        });
                                        view! {
                                            <button
                                                type="button"
                                                role="switch"
                                                aria-checked=move || if is_on.get() { "true" } else { "false" }
                                                class=move || if is_on.get() { "switch-btn on" } else { "switch-btn" }
                                                data-testid=test_id
                                                on:click=move |_| {
                                                    update_rule(key_tog.clone(), RuleValue::Bool(!is_on.get_untracked()));
                                                }
                                            >
                                                <span class="switch-thumb"></span>
                                                <span class="switch-text">{move || if is_on.get() { "ON" } else { "OFF" }}</span>
                                            </button>
                                        }.into_any()
                                    }
                                    RuleFieldKind::Enum { options } => {
                                        let key_val = key.clone();
                                        view! {
                                            <div class="seg-group">
                                                {options.into_iter().map(|opt| {
                                                    let key_sel = key.clone();
                                                    let key_chk = key_val.clone();
                                                    let val = opt.value.clone();
                                                    let val_chk = opt.value.clone();
                                                    let lbl = opt.label.clone();
                                                    let test_id = format!("rule-{}-opt-{}", key, opt.value);
                                                    let active = move || {
                                                        rules.get()
                                                            .get(&key_chk)
                                                            .and_then(RuleValue::as_str)
                                                            == Some(val_chk.as_str())
                                                    };
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class=move || if active() { "seg-btn active" } else { "seg-btn" }
                                                            data-testid=test_id
                                                            on:click=move |_| {
                                                                update_rule(key_sel.clone(), RuleValue::Enum(val.clone()));
                                                            }
                                                        >{lbl}</button>
                                                    }
                                                }).collect_view()}
                                            </div>
                                        }.into_any()
                                    }
                                }}
                            </div>
                        </div>
                    </Show>
                }
            }).collect_view()}
        </div>
    }
}

#[component]
pub fn RulesSummaryChips(rules: BTreeMap<String, RuleValue>) -> impl IntoView {
    let end_mode = rules
        .get("end_mode")
        .and_then(RuleValue::as_str)
        .unwrap_or("score_limit");
    let mut chips: Vec<String> = Vec::new();
    if end_mode == "fixed_rounds" {
        let r = rules
            .get("fixed_rounds")
            .and_then(RuleValue::as_i64)
            .unwrap_or(5);
        chips.push(if r == 1 {
            "1 Round".to_owned()
        } else {
            format!("{r} Rounds")
        });
    } else {
        let target = rules
            .get("target_score")
            .and_then(RuleValue::as_i64)
            .unwrap_or(100);
        chips.push(format!("First past {target} pts"));
        if rules
            .get("exact_reset_enabled")
            .and_then(RuleValue::as_bool)
            .unwrap_or(false)
        {
            let reset_to = rules
                .get("exact_reset_target")
                .and_then(RuleValue::as_i64)
                .unwrap_or(50);
            let max_r = rules
                .get("max_resets_per_game")
                .and_then(RuleValue::as_i64)
                .unwrap_or(1);
            chips.push(format!("Reset {target}→{reset_to} (×{max_r})"));
        }
    }
    let fail = rules
        .get("cabo_fail_penalty")
        .and_then(RuleValue::as_i64)
        .unwrap_or(10);
    chips.push(format!("CABO fail +{fail}"));
    let kamikaze = rules
        .get("kamikaze_enabled")
        .and_then(RuleValue::as_bool)
        .unwrap_or(true);
    chips.push(if kamikaze {
        "Kamikaze ON".to_owned()
    } else {
        "Kamikaze OFF".to_owned()
    });

    view! {
        <div class="rules-chips">
            {chips.into_iter().map(|text| view! {
                <span class="rule-chip">{text}</span>
            }).collect_view()}
        </div>
    }
}

#[component]
pub fn ScoreboardList(players: Vec<PlayerTableView>, winner_ids: Vec<PlayerId>) -> impl IntoView {
    let mut ranked = players;
    ranked.sort_by_key(|p| (p.total_score, p.name.clone()));

    view! {
        <div class="scoreboard-list" data-testid="scoreboard-list">
            {ranked.into_iter().enumerate().map(|(rank, player)| {
                let is_winner = winner_ids.contains(&player.id);
                let row_class = if is_winner { "score-row winner" } else { "score-row" };
                view! {
                    <div class=row_class>
                        <span class="score-rank">{if is_winner { "★".to_owned() } else { format!("#{}", rank + 1) }}</span>
                        <AvatarChip avatar=player.avatar size_class="avatar-sm" />
                        <span class="score-name">
                            {player.name.clone()}
                            {player.is_bot.then(|| view! { <span class="badge-bot">"BOT"</span> })}
                            {player.called_cabo.then(|| view! { <span class="badge-cabo">"CABO"</span> })}
                        </span>
                        <span class="score-val">{player.total_score}</span>
                    </div>
                }
            }).collect_view()}
        </div>
    }
}

#[component]
pub fn RoundSummaryCard(
    summary: RoundSummary,
    players: Vec<PlayerTableView>,
    is_game_over: bool,
    winner_ids: Vec<PlayerId>,
) -> impl IntoView {
    let caller_name = summary.cabo_caller.as_ref().and_then(|cid| {
        players
            .iter()
            .find(|p| &p.id == cid)
            .map(|p| p.name.clone())
    });
    let kamikaze_name = summary.kamikaze_player.as_ref().and_then(|kid| {
        players
            .iter()
            .find(|p| &p.id == kid)
            .map(|p| p.name.clone())
    });

    view! {
        <div class="summary-card" data-testid="round-summary">
            <div class="summary-header">
                <span class="summary-eyebrow">
                    {if is_game_over { "FINAL SHOWDOWN" } else { "ROUND COMPLETE" }}
                </span>
                <h2 class="summary-title">{format!("Round {} Results", summary.round_number)}</h2>
                <div class="summary-badges">
                    {summary.deck_depleted.then(|| view! {
                        <span class="sum-badge badge-neutral">"Deck Depleted"</span>
                    })}
                    {caller_name.map(|name| {
                        let ok = summary.cabo_success.unwrap_or(false);
                        if ok {
                            view! { <span class="sum-badge badge-good">{format!("CABO Success — {name}")}</span> }.into_any()
                        } else {
                            view! { <span class="sum-badge badge-bad">{format!("CABO Failed — {name}")}</span> }.into_any()
                        }
                    })}
                    {kamikaze_name.map(|name| view! {
                        <span class="sum-badge badge-kamikaze">{format!("KAMIKAZE! {name}!")}</span>
                    })}
                </div>
            </div>

            <div class="summary-rows">
                {summary.player_results.into_iter().map(|res| {
                    let is_match_winner = is_game_over && winner_ids.contains(&res.player_id);
                    let is_cabo_fail = summary.cabo_caller.as_ref() == Some(&res.player_id) && summary.cabo_success == Some(false);
                    let avatar = players.iter().find(|p| p.id == res.player_id).map(|p| p.avatar).unwrap_or_default();
                    let row_cls = if is_match_winner || (res.is_winner && !is_game_over) {
                        "summary-player-row highlight"
                    } else {
                        "summary-player-row"
                    };
                    view! {
                        <div class=row_cls>
                            <div class="summary-player-top">
                                <div class="summary-player-id">
                                    <AvatarChip avatar=avatar size_class="avatar-sm" />
                                    <span class="summary-player-name">{res.name.clone()}</span>
                                    {is_match_winner.then(|| view! { <span class="badge-crown">"WINNER"</span> })}
                                    {res.reset_triggered.then(|| view! { <span class="sum-badge badge-reset">"RESET!"</span> })}
                                    {is_cabo_fail.then(|| view! { <span class="sum-badge badge-bad">"CABO FAIL"</span> })}
                                </div>
                                <div class="summary-scores">
                                    <span class="sum-raw">{format!("Hand {}", res.raw_sum)}</span>
                                    <span class="sum-delta">{format!("+{}", res.round_delta)}</span>
                                    <span class="sum-total">{format!("Total {}", res.new_total)}</span>
                                </div>
                            </div>
                            <div class="summary-hand">
                                {res.cards.into_iter().map(|v| view! {
                                    <CardFace value=v extra_class="card-xs" />
                                }).collect_view()}
                            </div>
                        </div>
                    }
                }).collect_view()}
            </div>
        </div>
    }
}
