//! Leptos 0.8 CSR WebAssembly client for OFFLINE ARENA (Phone Controller & `/tv` Mirror).

mod audio;
mod components;
mod games;
mod packs;
mod phone_view;
mod state;
mod tv_view;
mod ws;

use leptos::prelude::*;
use phone_view::PhoneView;
use state::AppState;
use tv_view::TvView;
use wasm_bindgen::prelude::wasm_bindgen;
use ws::start_ws_client;

fn is_tv_pathname() -> bool {
    web_sys::window()
        .and_then(|w| w.location().pathname().ok())
        .is_some_and(|p| p == "/tv" || p.starts_with("/tv/"))
}

#[component]
fn App() -> impl IntoView {
    let tv_route = is_tv_pathname();
    let state = AppState::new(tv_route);
    provide_context(state);

    // Kick off WebSocket once the reactive root is mounted.
    Effect::new(move |_| {
        start_ws_client(state);
    });

    view! {
        <div class=if tv_route { "arena-root arena-tv" } else { "arena-root arena-phone" }>
            <div class="studio-backdrop" aria-hidden="true">
                <div class="beam beam-cyan"></div>
                <div class="beam beam-magenta"></div>
                <div class="beam beam-gold"></div>
                <div class="stage-grid"></div>
            </div>
            <main class="arena-main">
                {if tv_route {
                    view! { <TvView /> }.into_any()
                } else {
                    view! { <PhoneView /> }.into_any()
                }}
            </main>
        </div>
    }
}

#[wasm_bindgen(start)]
pub fn start_app() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}
