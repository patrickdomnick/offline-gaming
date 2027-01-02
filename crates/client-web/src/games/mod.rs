//! Phone controller and `/tv` stage mirror views for all 7 expansion games.

pub mod exploding_kittens;
pub mod flip7;
pub mod flip7_vengeance;
pub mod nope;
pub mod skyjo;
pub mod uno;
pub mod wizard;

use crate::components::{AvatarChip, ConnectionBadge, MuteButton};
use crate::packs::{has_custom_title, localized_title};
use crate::state::AppState;
use leptos::prelude::*;
use platform_core::PlayerId;

/// Shared compact phone header displaying the localized title, round badge, turn pill, and icons.
#[component]
pub fn GamePhoneHeader(
    game_id: &'static str,
    default_title: &'static str,
    round_label: String,
    turn_label: String,
    is_my_turn: bool,
) -> impl IntoView {
    let state = expect_context::<AppState>();
    let turn_cls = if is_my_turn {
        "turn-pill your-turn"
    } else {
        "turn-pill"
    };
    let title_info = move || {
        let pack = state.active_pack_for(game_id);
        let t = localized_title(pack.as_ref(), default_title);
        let custom = has_custom_title(pack.as_ref());
        (t, custom)
    };

    view! {
        <header class="phone-header table-header">
            <div class="header-left-group">
                <span class="round-chip">{round_label}</span>
                <span class="mini-game-title" data-testid=move || if title_info().1 { Some("pack-custom-title") } else { None }>
                    {move || title_info().0}
                </span>
                <span class=turn_cls data-testid="turn-indicator">{turn_label}</span>
            </div>
            <div class="header-actions">
                <ConnectionBadge />
                <MuteButton />
            </div>
        </header>
    }
}

/// Shared TV stage top bar with localized game title, round pill, status pill, and room code.
#[component]
pub fn GameTvTopBar(
    game_id: &'static str,
    default_title: &'static str,
    round_label: String,
    status_text: String,
) -> impl IntoView {
    let state = expect_context::<AppState>();
    let room_code = move || {
        state
            .room
            .get()
            .map(|r| r.room_code.as_str().to_owned())
            .unwrap_or_default()
    };
    let title_info = move || {
        let pack = state.active_pack_for(game_id);
        let t = localized_title(pack.as_ref(), default_title);
        let custom = has_custom_title(pack.as_ref());
        (t, custom)
    };

    view! {
        <header class="tv-topbar">
            <div class="tv-brand">
                <span
                    class="tv-brand-mark"
                    data-testid=move || if title_info().1 { Some("pack-custom-title") } else { None }
                >
                    {move || title_info().0}
                </span>
                <span class="tv-round-pill">{round_label}</span>
                <span class="tv-status-pill">{status_text}</span>
            </div>
            <div class="tv-top-right">
                <span class="tv-room-badge">{move || format!("ROOM {}", room_code())}</span>
                <ConnectionBadge />
                <MuteButton />
            </div>
        </header>
    }
}

/// Compact reusable spectator banner shown when the local player is demoted or joined late.
#[component]
pub fn SpectatorBanner() -> impl IntoView {
    let state = expect_context::<AppState>();
    let room_code = move || {
        state
            .room
            .get()
            .map(|r| r.room_code.as_str().to_owned())
            .unwrap_or_default()
    };
    view! {
        <div class="spectator-banner" data-testid="spectator-badge">
            {move || format!("SPECTATING ROOM {} — you'll join next game!", room_code())}
        </div>
    }
}

/// Simple generic leaderboard row used in sidebars and TV summaries.
#[component]
pub fn SimpleScoreRow(
    rank_label: String,
    avatar: platform_core::AvatarId,
    name: String,
    is_bot: bool,
    score_text: String,
    #[prop(default = false)] is_winner: bool,
    #[prop(default = None)] badge: Option<String>,
) -> impl IntoView {
    let cls = if is_winner {
        "score-row winner"
    } else {
        "score-row"
    };
    view! {
        <div class=cls>
            <span class="score-rank">{rank_label}</span>
            <AvatarChip avatar=avatar size_class="avatar-sm" />
            <span class="score-name">
                {name}
                {is_bot.then(|| view! { <span class="badge-bot">"BOT"</span> })}
                {badge.map(|b| view! { <span class="sum-badge badge-neutral">{b}</span> })}
            </span>
            <span class="score-val">{score_text}</span>
        </div>
    }
}

/// Helper to dispatch phone rendering for any of the 7 expansion games.
pub fn render_game_phone(state: AppState, game_id: &str, view_json: serde_json::Value) -> AnyView {
    match game_id {
        game_uno::GAME_ID => uno::render_phone(state, view_json),
        game_flip7::GAME_ID => flip7::render_phone(state, view_json),
        game_flip7_vengeance::GAME_ID => flip7_vengeance::render_phone(state, view_json),
        game_nope::GAME_ID => nope::render_phone(state, view_json),
        game_skyjo::GAME_ID => skyjo::render_phone(state, view_json),
        game_exploding_kittens::GAME_ID => exploding_kittens::render_phone(state, view_json),
        game_wizard::GAME_ID => wizard::render_phone(state, view_json),
        _ => view! {
            <div class="panel-card loading-panel">
                <div class="hero-kicker">"UNKNOWN GAME"</div>
                <p class="muted-text">{format!("No phone view registered for '{game_id}'.")}</p>
            </div>
        }
        .into_any(),
    }
}

/// Helper to dispatch TV stage rendering for any of the 7 expansion games.
pub fn render_game_tv(state: AppState, game_id: &str, view_json: serde_json::Value) -> AnyView {
    match game_id {
        game_uno::GAME_ID => uno::render_tv(state, view_json),
        game_flip7::GAME_ID => flip7::render_tv(state, view_json),
        game_flip7_vengeance::GAME_ID => flip7_vengeance::render_tv(state, view_json),
        game_nope::GAME_ID => nope::render_tv(state, view_json),
        game_skyjo::GAME_ID => skyjo::render_tv(state, view_json),
        game_exploding_kittens::GAME_ID => exploding_kittens::render_tv(state, view_json),
        game_wizard::GAME_ID => wizard::render_tv(state, view_json),
        _ => view! {
            <div class="tv-boot-card">
                <h1 class="tv-title">{format!("Unknown game: {game_id}")}</h1>
            </div>
        }
        .into_any(),
    }
}

/// Small helper to display a player's name safely by ID.
pub fn lookup_name<'a>(
    ids_names: impl IntoIterator<Item = (&'a PlayerId, &'a str)>,
    target: &PlayerId,
) -> String {
    ids_names
        .into_iter()
        .find(|(id, _)| *id == target)
        .map(|(_, name)| (*name).to_owned())
        .unwrap_or_else(|| "Player".to_owned())
}
