use crate::packs::{card_asset_url, compatible_packs, localized_label};
use crate::state::{AppState, ConnectionStatus, PendingReveal};
use game_cabo::{CardAbility, PlayerTableView, RoundSummary, card_ability};
use leptos::prelude::*;
use platform_core::{
    AvatarId, ClientMsg, GameDescriptor, PlayerId, RevealReason, RuleFieldKind, RuleFieldSchema,
    RuleValue, SfxCue,
};
use std::collections::BTreeMap;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};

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

/// Universal mod-aware card component used across CABO and all 7 expansion games.
///
/// Renders `<img class="mod-card-img" data-mod-card-key=... data-mod-pack=...>` when the
/// active Visual Pack defines an asset for `card_key`, otherwise crisp procedural artwork.
/// Always keeps `.card-face` strictly for face-up cards and `.card-back` strictly for
/// face-down cards (never both).
#[component]
pub fn ModCard(
    card_key: String,
    label: String,
    #[prop(default = None)] sublabel: Option<String>,
    #[prop(default = None)] accent_hex: Option<String>,
    #[prop(default = "card-md")] size_class: &'static str,
    #[prop(default = false)] face_down: bool,
    #[prop(default = false)] selected: bool,
    #[prop(default = None)] slot_label: Option<String>,
    #[prop(default = None)] badge: Option<String>,
    #[prop(default = None)] rank_corner: Option<String>,
    #[prop(default = "")] extra_class: &'static str,
) -> impl IntoView {
    let state = expect_context::<AppState>();

    view! {
        {move || {
            let pack = state.active_pack();
            let img_url = card_asset_url(pack.as_ref(), &card_key);
            let pack_id = pack.as_ref().map(|p| p.id.clone()).unwrap_or_default();
            let display_label = localized_label(pack.as_ref(), &card_key, &label);
            let base = if face_down { "playing-card card-back" } else { "playing-card card-face" };
            let sel_cls = if selected { "mod-selected" } else { "" };
            let accent = accent_hex.clone().unwrap_or_else(|| if face_down { "#d4af37".to_owned() } else { "#6c5ce7".to_owned() });

            if let Some(url) = img_url {
                let cls = format!("{base} mod-card-skinned {size_class} {sel_cls} {extra_class}");
                let style = format!("border-color: {accent};");
                view! {
                    <div class=cls style=style>
                        <img
                            class="mod-card-img"
                            data-mod-card-key=card_key.clone()
                            data-mod-pack=pack_id
                            src=url
                            alt=display_label
                            draggable="false"
                        />
                        {rank_corner.clone().map(|r| view! { <span class="mod-card-corner-rank">{r}</span> })}
                        {badge.clone().map(|b| view! { <span class="mod-card-badge">{b}</span> })}
                        {slot_label.clone().map(|lbl| view! { <span class="card-slot-tag">{lbl}</span> })}
                    </div>
                }.into_any()
            } else if face_down {
                let cls = format!("{base} {size_class} {sel_cls} {extra_class}");
                view! {
                    <div class=cls>
                        <div class="card-back-pattern">
                            <span class="card-back-diamond">"◆"</span>
                        </div>
                        {slot_label.clone().map(|lbl| view! { <span class="card-slot-tag">{lbl}</span> })}
                    </div>
                }.into_any()
            } else {
                let cls = format!("{base} mod-card-procedural {size_class} {sel_cls} {extra_class}");
                let style = format!(
                    "border-color: {accent}; background: linear-gradient(165deg, #fffef9 0%, color-mix(in srgb, {accent} 18%, #f1effa) 100%);"
                );
                let corner_style = format!("color: {accent};");
                let rank_style = format!("color: color-mix(in srgb, {accent} 65%, #161133);");
                let is_long = display_label.chars().count() > 3;
                let rank_cls = if is_long { "card-rank mod-rank-word" } else { "card-rank" };
                view! {
                    <div class=cls style=style>
                        <span class="card-corner card-corner-tl" style=corner_style.clone()>
                            {rank_corner.clone().unwrap_or_else(|| display_label.chars().take(2).collect())}
                        </span>
                        <div class="card-center">
                            <span class=rank_cls style=rank_style>{display_label}</span>
                            {sublabel.clone().map(|sub| view! {
                                <span class="card-ability-row mod-sub-pill">{sub}</span>
                            })}
                            {badge.clone().map(|b| view! {
                                <span class="mod-card-badge-inline">{b}</span>
                            })}
                        </div>
                        <span class="card-corner card-corner-br" style=corner_style>
                            {rank_corner.clone().unwrap_or_else(|| label.chars().take(2).collect())}
                        </span>
                        {slot_label.clone().map(|lbl| view! { <span class="card-slot-tag">{lbl}</span> })}
                    </div>
                }.into_any()
            }
        }}
    }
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
    let state = expect_context::<AppState>();
    let card_key = format!("rank_{value}");
    let (tier_class, badge, icon_kind) = card_style_info(value);

    view! {
        {move || {
            let pack = state.active_pack();
            if let Some(url) = card_asset_url(pack.as_ref(), &card_key) {
                let pack_id = pack.as_ref().map(|p| p.id.clone()).unwrap_or_default();
                let alt = localized_label(pack.as_ref(), &card_key, &format!("CABO {value}"));
                let corner = value.to_string();
                view! {
                    <div class=format!("playing-card card-face mod-card-skinned {tier_class} {extra_class}")>
                        <img
                            class="mod-card-img"
                            data-mod-card-key=card_key.clone()
                            data-mod-pack=pack_id
                            src=url
                            alt=alt
                            draggable="false"
                        />
                        <span class="mod-card-corner-rank">{corner}</span>
                        {slot_label.clone().map(|lbl| view! { <span class="card-slot-tag">{lbl}</span> })}
                    </div>
                }.into_any()
            } else {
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
                        {slot_label.clone().map(|lbl| view! { <span class="card-slot-tag">{lbl}</span> })}
                    </div>
                }.into_any()
            }
        }}
    }
}

#[component]
pub fn CardBack(
    #[prop(default = "")] extra_class: &'static str,
    #[prop(default = None)] slot_label: Option<String>,
) -> impl IntoView {
    let state = expect_context::<AppState>();

    view! {
        {move || {
            let pack = state.active_pack();
            if let Some(url) = card_asset_url(pack.as_ref(), "back") {
                let pack_id = pack.as_ref().map(|p| p.id.clone()).unwrap_or_default();
                view! {
                    <div class=format!("playing-card card-back mod-card-skinned {extra_class}")>
                        <img
                            class="mod-card-img"
                            data-mod-card-key="back"
                            data-mod-pack=pack_id
                            src=url
                            alt="Card Back"
                            draggable="false"
                        />
                        {slot_label.clone().map(|lbl| view! { <span class="card-slot-tag">{lbl}</span> })}
                    </div>
                }.into_any()
            } else {
                view! {
                    <div class=format!("playing-card card-back {extra_class}")>
                        <div class="card-back-pattern">
                            <span class="card-back-diamond">"◆"</span>
                        </div>
                        {slot_label.clone().map(|lbl| view! { <span class="card-slot-tag">{lbl}</span> })}
                    </div>
                }.into_any()
            }
        }}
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
    let state = expect_context::<AppState>();
    let selected_id = state
        .room
        .get_untracked()
        .map(|r| r.selected_game_id)
        .unwrap_or_else(|| game_cabo::GAME_ID.to_owned());

    let chips: Vec<String> = if selected_id == game_cabo::GAME_ID {
        cabo_rule_chips(&rules)
    } else if let Some(desc) = state
        .game_catalog
        .get_untracked()
        .into_iter()
        .find(|d| d.id == selected_id)
    {
        desc.rule_schema
            .iter()
            .filter(|f| is_field_visible(f, &rules))
            .filter_map(|f| {
                let val = rules.get(&f.key)?;
                let text = match (&f.kind, val) {
                    (RuleFieldKind::Bool, RuleValue::Bool(b)) => {
                        format!("{}: {}", f.label, if *b { "ON" } else { "OFF" })
                    }
                    (RuleFieldKind::Int { .. }, RuleValue::Int(n)) => format!("{}: {n}", f.label),
                    (RuleFieldKind::Enum { options }, RuleValue::Enum(s)) => {
                        let lbl = options
                            .iter()
                            .find(|o| &o.value == s)
                            .map(|o| o.label.as_str())
                            .unwrap_or(s.as_str());
                        format!("{}: {lbl}", f.label)
                    }
                    _ => return None,
                };
                Some(text)
            })
            .take(6)
            .collect()
    } else {
        Vec::new()
    };

    view! {
        <div class="rules-chips">
            {chips.into_iter().map(|text| view! {
                <span class="rule-chip">{text}</span>
            }).collect_view()}
        </div>
    }
}

fn cabo_rule_chips(rules: &BTreeMap<String, RuleValue>) -> Vec<String> {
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
    chips
}

/// Shared host/guest footer for round end and game over screens across all 7 new games.
#[component]
pub fn RoundControlsFooter(is_game_over: bool, is_host: bool, is_spectator: bool) -> impl IntoView {
    let state = expect_context::<AppState>();
    if is_host && !is_spectator {
        if is_game_over {
            view! {
                <button
                    type="button"
                    class="btn btn-primary btn-xl"
                    data-testid="return-lobby-btn"
                    on:click=move |_| state.send(ClientMsg::ReturnToLobby)
                >"BACK TO LOBBY"</button>
            }
            .into_any()
        } else {
            view! {
                <button
                    type="button"
                    class="btn btn-primary btn-xl"
                    data-testid="next-round-btn"
                    on:click=move |_| state.send(ClientMsg::NextRound)
                >"NEXT ROUND"</button>
            }
            .into_any()
        }
    } else {
        view! { <div class="waiting-note">"Waiting for Host…"</div> }.into_any()
    }
}

/// Host-only Visual Pack manager: select, upload `.zip`, hot-reload, or delete packs.
#[component]
pub fn VisualPackManager(selected_game_id: Signal<String>) -> impl IntoView {
    let state = expect_context::<AppState>();
    let busy = RwSignal::new(false);

    let on_upload = move |ev: web_sys::Event| {
        let Some(input) = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
        else {
            return;
        };
        let Some(files) = input.files() else {
            return;
        };
        let Some(file) = files.get(0) else {
            return;
        };
        let file_name = file.name();
        let token = state
            .session_token
            .get_untracked()
            .map(|t| t.as_str().to_owned())
            .unwrap_or_default();
        input.set_value("");
        busy.set(true);
        state
            .pack_status
            .set(Some((true, format!("Uploading {file_name}…"))));

        spawn_local(async move {
            let res = upload_pack_zip(&token, &file).await;
            busy.set(false);
            match res {
                Ok(msg) => {
                    state.pack_status.set(Some((true, msg)));
                    state.play_cue(SfxCue::ButtonTap);
                }
                Err(err) => {
                    state.pack_status.set(Some((false, err.clone())));
                    state.flash_error(err);
                }
            }
        });
    };

    let on_reload = move |_| {
        let token = state
            .session_token
            .get_untracked()
            .map(|t| t.as_str().to_owned())
            .unwrap_or_default();
        busy.set(true);
        state
            .pack_status
            .set(Some((true, "Reloading packs…".to_owned())));
        spawn_local(async move {
            match call_pack_api(&token, "POST", "/api/packs/reload").await {
                Ok(text) => {
                    let count = serde_json::from_str::<Vec<serde_json::Value>>(&text)
                        .map(|v| v.len())
                        .unwrap_or(0);
                    state
                        .pack_status
                        .set(Some((true, format!("Reloaded {count} pack(s)."))));
                    state.send_reload_visual_packs();
                }
                Err(err) => {
                    state.pack_status.set(Some((false, err.clone())));
                    state.flash_error(err);
                }
            }
            busy.set(false);
        });
    };

    let active_pack_id = move || {
        let gid = selected_game_id.get();
        state
            .active_packs
            .get()
            .get(&gid)
            .cloned()
            .unwrap_or_default()
    };

    view! {
        <div class="panel-card pack-manager" data-testid="visual-pack-manager">
            <div class="section-head">
                <h2>"Visual Packs & Mods"</h2>
                <button
                    type="button"
                    class="btn btn-ghost btn-xs"
                    data-testid="pack-reload-btn"
                    disabled=move || busy.get()
                    on:click=on_reload
                >"Reload"</button>
            </div>

            <label class="field-label" for="pack-selector">"Active Theme / Art Pack"</label>
            <select
                id="pack-selector"
                class="select-input"
                data-testid="pack-selector"
                prop:value=active_pack_id
                on:change=move |ev| {
                    let val = event_target_value(&ev);
                    let gid = selected_game_id.get_untracked();
                    let next = if val.is_empty() { None } else { Some(val) };
                    state.send_select_visual_pack(gid, next);
                    state.play_cue(SfxCue::ButtonTap);
                }
            >
                <option value="">"Built-in Studio Default"</option>
                {move || {
                    let gid = selected_game_id.get();
                    let packs = state.visual_packs.get();
                    compatible_packs(&gid, &packs)
                        .into_iter()
                        .map(|p| {
                            let label = format!("{} v{}", p.name, p.version);
                            view! { <option value=p.id.clone()>{label}</option> }
                        })
                        .collect_view()
                }}
            </select>

            <div class="pack-pills-list">
                <button
                    type="button"
                    class=move || if active_pack_id().is_empty() { "pack-pill active" } else { "pack-pill" }
                    data-testid="pack-select-builtin"
                    on:click=move |_| {
                        let gid = selected_game_id.get_untracked();
                        state.send_select_visual_pack(gid, None);
                    }
                >"Built-in"</button>

                {move || {
                    let gid = selected_game_id.get();
                    let packs = state.visual_packs.get();
                    let current = active_pack_id();
                    compatible_packs(&gid, &packs)
                        .into_iter()
                        .map(|p| {
                            let id_sel = p.id.clone();
                            let id_del = p.id.clone();
                            let id_chk = p.id.clone();
                            let name_del = p.name.clone();
                            let is_active = current == id_chk;
                            let sel_test = format!("pack-select-{}", p.id);
                            let del_test = format!("pack-delete-{}", p.id);
                            view! {
                                <div class=if is_active { "pack-chip-wrap active" } else { "pack-chip-wrap" }>
                                    <button
                                        type="button"
                                        class="preset-chip-btn"
                                        data-testid=sel_test
                                        on:click=move |_| {
                                            let gid = selected_game_id.get_untracked();
                                            state.send_select_visual_pack(gid, Some(id_sel.clone()));
                                        }
                                    >{p.name.clone()}</button>
                                    <button
                                        type="button"
                                        class="preset-del-btn"
                                        data-testid=del_test
                                        title=format!("Delete {}", p.name)
                                        disabled=move || busy.get()
                                        on:click=move |_| {
                                            let token = state
                                                .session_token
                                                .get_untracked()
                                                .map(|t| t.as_str().to_owned())
                                                .unwrap_or_default();
                                            let pid = id_del.clone();
                                            let pname = name_del.clone();
                                            busy.set(true);
                                            spawn_local(async move {
                                                let path = format!("/api/packs/{pid}");
                                                match call_pack_api(&token, "DELETE", &path).await {
                                                    Ok(_) => {
                                                        state.pack_status.set(Some((true, format!("Deleted pack \"{pname}\"."))));
                                                    }
                                                    Err(err) => {
                                                        state.pack_status.set(Some((false, err.clone())));
                                                        state.flash_error(err);
                                                    }
                                                }
                                                busy.set(false);
                                            });
                                        }
                                    >"×"</button>
                                </div>
                            }
                        })
                        .collect_view()
                }}
            </div>

            <div class="pack-upload-row">
                <label class="pack-upload-label" for="pack-upload-input">
                    "Import Visual Pack (.zip)"
                </label>
                <input
                    id="pack-upload-input"
                    type="file"
                    accept=".zip"
                    class="pack-file-input"
                    data-testid="pack-upload-input"
                    disabled=move || busy.get()
                    on:change=on_upload
                />
            </div>

            {move || state.pack_status.get().map(|(ok, msg)| {
                let cls = if ok { "pack-status ok" } else { "pack-status err" };
                view! { <div class=cls data-testid="pack-status">{msg}</div> }
            })}
        </div>
    }
}

async fn upload_pack_zip(session_token: &str, file: &web_sys::File) -> Result<String, String> {
    let window = web_sys::window().ok_or_else(|| "missing window".to_owned())?;
    let headers = web_sys::Headers::new().map_err(|_| "failed to create headers".to_owned())?;
    headers
        .set("X-Session-Token", session_token)
        .map_err(|_| "failed to set token header".to_owned())?;
    headers
        .set("Content-Type", "application/zip")
        .map_err(|_| "failed to set content-type".to_owned())?;

    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_headers(&headers);
    init.set_body(file);

    let req = web_sys::Request::new_with_str_and_init("/api/packs/import", &init)
        .map_err(|_| "failed to construct upload request".to_owned())?;
    let resp_val = JsFuture::from(window.fetch_with_request(&req))
        .await
        .map_err(|_| "network error uploading pack".to_owned())?;
    let resp: web_sys::Response = resp_val
        .dyn_into()
        .map_err(|_| "invalid upload response".to_owned())?;
    let text_promise = resp
        .text()
        .map_err(|_| "failed to read upload response".to_owned())?;
    let text = JsFuture::from(text_promise)
        .await
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default();

    if resp.ok() {
        let name = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| {
                v.get("name")
                    .and_then(|s| s.as_str())
                    .map(ToOwned::to_owned)
            })
            .unwrap_or_else(|| "Visual Pack".to_owned());
        Ok(format!("Imported \"{name}\"!"))
    } else {
        Err(extract_api_error(&text, resp.status()))
    }
}

async fn call_pack_api(session_token: &str, method: &str, path: &str) -> Result<String, String> {
    let window = web_sys::window().ok_or_else(|| "missing window".to_owned())?;
    let headers = web_sys::Headers::new().map_err(|_| "failed to create headers".to_owned())?;
    headers
        .set("X-Session-Token", session_token)
        .map_err(|_| "failed to set token header".to_owned())?;

    let init = web_sys::RequestInit::new();
    init.set_method(method);
    init.set_headers(&headers);

    let req = web_sys::Request::new_with_str_and_init(path, &init)
        .map_err(|_| "failed to construct request".to_owned())?;
    let resp_val = JsFuture::from(window.fetch_with_request(&req))
        .await
        .map_err(|_| "network error calling pack API".to_owned())?;
    let resp: web_sys::Response = resp_val
        .dyn_into()
        .map_err(|_| "invalid response".to_owned())?;
    let text = match resp.text() {
        Ok(p) => JsFuture::from(p)
            .await
            .ok()
            .and_then(|v| v.as_string())
            .unwrap_or_default(),
        Err(_) => String::new(),
    };
    if resp.ok() {
        Ok(text)
    } else {
        Err(extract_api_error(&text, resp.status()))
    }
}

fn extract_api_error(body: &str, status: u16) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            v.get("error")
                .and_then(|s| s.as_str())
                .map(ToOwned::to_owned)
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Pack request failed (HTTP {status})"))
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

/// Universal Private Reveal modal supporting both CABO Hold-to-Peek and multi-card peeks
/// such as Exploding Kittens `See the Future`.
#[component]
pub fn PrivateRevealModal(reveal: PendingReveal) -> impl IntoView {
    let state = expect_context::<AppState>();
    let holding = RwSignal::new(false);

    let is_hold_mode = matches!(
        reveal.reason,
        RevealReason::InitialPeek | RevealReason::PeekOwn | RevealReason::SpyOther
    ) && reveal.cards.len() == 1;

    let reason_tag = match reveal.reason {
        RevealReason::InitialPeek => "INITIAL PEEK",
        RevealReason::PeekOwn => "PEEK ABILITY",
        RevealReason::SpyOther => "SPY ABILITY",
        RevealReason::SeeFuture => "SEE THE FUTURE",
        RevealReason::SecretInspect => "SECRET INSPECT",
    };

    if is_hold_mode {
        let card = reveal.cards[0].clone();
        let cabo_val = card.numeric_value;
        view! {
            <div class="reveal-backdrop" role="dialog" aria-modal="true" data-testid="private-reveal-modal">
                <div class="reveal-card-box">
                    <div class="reveal-eyebrow">{reason_tag}</div>
                    <h2 class="reveal-title">{reveal.title}</h2>
                    <p class="reveal-sub">{reveal.subtitle}</p>

                    <div class="reveal-stage">
                        {move || if holding.get() {
                            if let Some(val) = cabo_val {
                                view! {
                                    <div data-testid="revealed-card-value">
                                        <CardFace value=val extra_class="card-lg reveal-pop" />
                                    </div>
                                }.into_any()
                            } else {
                                view! {
                                    <div data-testid="revealed-card-value">
                                        <ModCard
                                            card_key=card.card_key.clone()
                                            label=card.label.clone()
                                            sublabel=card.sublabel.clone()
                                            accent_hex=Some(card.accent_hex.clone())
                                            size_class="card-lg"
                                            extra_class="reveal-pop"
                                        />
                                    </div>
                                }.into_any()
                            }
                        } else {
                            view! {
                                <div class="reveal-hidden-cover">
                                    <CardBack extra_class="card-lg" />
                                    <span class="reveal-shield-label">"HIDDEN"</span>
                                </div>
                            }.into_any()
                        }}
                    </div>

                    <button
                        type="button"
                        class=move || if holding.get() { "btn btn-hold holding" } else { "btn btn-hold" }
                        data-testid="hold-to-reveal-btn"
                        on:pointerdown=move |_| holding.set(true)
                        on:pointerup=move |_| holding.set(false)
                        on:pointerleave=move |_| holding.set(false)
                        on:pointercancel=move |_| holding.set(false)
                        on:keydown=move |ev| {
                            let key = ev.key();
                            if key == " " || key == "Enter" {
                                holding.set(true);
                            }
                        }
                        on:keyup=move |ev| {
                            let key = ev.key();
                            if key == " " || key == "Enter" {
                                holding.set(false);
                            }
                        }
                    >
                        {move || if holding.get() { "SHOWING — RELEASE TO HIDE" } else { "HOLD TO REVEAL" }}
                    </button>

                    <button
                        type="button"
                        class="btn btn-secondary btn-md action-full"
                        data-testid="dismiss-reveal-btn"
                        on:click=move |_| {
                            holding.set(false);
                            state.private_reveal.set(None);
                        }
                    >"Got It (Hide)"</button>
                </div>
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="reveal-backdrop" role="dialog" aria-modal="true" data-testid="private-reveal-modal">
                <div class="reveal-card-box reveal-multi-box">
                    <div class="reveal-eyebrow">{reason_tag}</div>
                    <h2 class="reveal-title">{reveal.title}</h2>
                    <p class="reveal-sub">{reveal.subtitle}</p>

                    <div class="reveal-multi-grid" data-testid="revealed-multi-cards">
                        {reveal.cards.into_iter().enumerate().map(|(idx, card)| {
                            let pos_tag = if idx == 0 {
                                "#1 TOP".to_owned()
                            } else {
                                format!("#{}", idx + 1)
                            };
                            view! {
                                <div class="reveal-multi-slot" data-testid=format!("revealed-card-{idx}")>
                                    <span class="reveal-order-pill">{pos_tag}</span>
                                    <ModCard
                                        card_key=card.card_key
                                        label=card.label.clone()
                                        sublabel=card.sublabel
                                        accent_hex=Some(card.accent_hex)
                                        size_class="card-md"
                                    />
                                    <span class="reveal-multi-name">{card.label}</span>
                                </div>
                            }
                        }).collect_view()}
                    </div>

                    <button
                        type="button"
                        class="btn btn-primary btn-lg action-full"
                        data-testid="dismiss-reveal-btn"
                        on:click=move |_| state.private_reveal.set(None)
                    >"Dismiss"</button>
                </div>
            </div>
        }
        .into_any()
    }
}
