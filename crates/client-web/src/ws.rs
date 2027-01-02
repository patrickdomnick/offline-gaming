use crate::state::{AppState, ConnectionStatus, clear_ws_sender, set_ws_sender};
use futures_util::{SinkExt, StreamExt};
use gloo_net::websocket::{Message, futures::WebSocket};
use gloo_timers::callback::{Interval, Timeout};
use leptos::prelude::{GetUntracked, Set};
use platform_core::{ClientMsg, ServerMsg};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use wasm_bindgen_futures::spawn_local;

thread_local! {
    static PING_INTERVAL: RefCell<Option<Interval>> = const { RefCell::new(None) };
    static RECONNECT_TIMER: RefCell<Option<Timeout>> = const { RefCell::new(None) };
}

fn ws_url() -> String {
    let Some(window) = web_sys::window() else {
        return "ws://127.0.0.1:8080/ws".to_owned();
    };
    let location = window.location();
    let protocol = location.protocol().unwrap_or_else(|_| "http:".to_owned());
    let host = location
        .host()
        .unwrap_or_else(|_| "127.0.0.1:8080".to_owned());
    let scheme = if protocol == "https:" { "wss" } else { "ws" };
    format!("{scheme}://{host}/ws")
}

/// Starts the resilient WebSocket loop deriving its URL dynamically from `window.location`.
pub fn start_ws_client(state: AppState) {
    connect_with_attempt(state, 0);
}

fn connect_with_attempt(state: AppState, attempt: u32) {
    state.connection.set(if attempt == 0 {
        ConnectionStatus::Connecting
    } else {
        ConnectionStatus::Reconnecting
    });

    let url = ws_url();
    let Ok(ws) = WebSocket::open(&url) else {
        schedule_reconnect(state, attempt);
        return;
    };

    let (write, mut read) = ws.split();
    let writer = Rc::new(RefCell::new(Some(write)));
    let queue: Rc<RefCell<VecDeque<String>>> = Rc::new(RefCell::new(VecDeque::new()));
    let flushing = Rc::new(RefCell::new(false));
    let closed = Rc::new(RefCell::new(false));

    let writer_for_send = Rc::clone(&writer);
    let queue_for_send = Rc::clone(&queue);
    let flushing_for_send = Rc::clone(&flushing);
    let closed_for_send = Rc::clone(&closed);

    let send_fn = move |msg: ClientMsg| {
        if *closed_for_send.borrow() {
            return;
        }
        let Ok(json) = serde_json::to_string(&msg) else {
            return;
        };
        queue_for_send.borrow_mut().push_back(json);
        if *flushing_for_send.borrow() {
            return;
        }
        *flushing_for_send.borrow_mut() = true;

        let writer_ref = Rc::clone(&writer_for_send);
        let queue_ref = Rc::clone(&queue_for_send);
        let flushing_ref = Rc::clone(&flushing_for_send);
        let closed_ref = Rc::clone(&closed_for_send);

        spawn_local(async move {
            loop {
                if *closed_ref.borrow() {
                    break;
                }
                let next_msg = queue_ref.borrow_mut().pop_front();
                let Some(payload) = next_msg else {
                    break;
                };
                let mut opt_sink = writer_ref.borrow_mut().take();
                if let Some(ref mut sink) = opt_sink {
                    let send_ok = sink.send(Message::Text(payload)).await.is_ok();
                    if writer_ref.borrow().is_none() {
                        *writer_ref.borrow_mut() = opt_sink;
                    }
                    if send_ok {
                        state.connection.set(ConnectionStatus::Connected);
                    } else {
                        *closed_ref.borrow_mut() = true;
                        break;
                    }
                } else {
                    break;
                }
            }
            *flushing_ref.borrow_mut() = false;
        });
    };
    set_ws_sender(send_fn);

    // Keep mobile Wi-Fi WebSockets alive across idle periods.
    let ping_interval = Interval::new(15_000, move || {
        crate::state::send_client_msg(ClientMsg::Ping);
    });
    PING_INTERVAL.with(|cell| {
        *cell.borrow_mut() = Some(ping_interval);
    });

    state.send_handshake_on_connect();

    let closed_for_read = Rc::clone(&closed);
    spawn_local(async move {
        let mut received_any = false;
        while let Some(item) = read.next().await {
            match item {
                Ok(Message::Text(text)) => {
                    received_any = true;
                    state.connection.set(ConnectionStatus::Connected);
                    match serde_json::from_str::<ServerMsg>(&text) {
                        Ok(server_msg) => state.handle_server_msg(server_msg),
                        Err(err) => {
                            web_sys::console::error_1(
                                &format!("Failed to decode ServerMsg: {err}").into(),
                            );
                            if !state.joined.get_untracked() {
                                state.auto_resuming.set(false);
                                state.pending_join.set(None);
                            }
                            state.flash_error(
                                "Client/server protocol mismatch — please refresh the page."
                                    .to_owned(),
                            );
                        }
                    }
                }
                Ok(Message::Bytes(_)) => {}
                Err(_) => break,
            }
        }

        *closed_for_read.borrow_mut() = true;
        clear_ws_sender();
        PING_INTERVAL.with(|cell| {
            *cell.borrow_mut() = None;
        });
        let next_attempt = if received_any { 0 } else { attempt + 1 };
        schedule_reconnect(state, next_attempt);
    });
}

fn schedule_reconnect(state: AppState, attempt: u32) {
    state.connection.set(ConnectionStatus::Reconnecting);
    let delay_ms = (500u32.saturating_mul(1u32 << attempt.min(4))).min(8000);
    let timeout = Timeout::new(delay_ms, move || {
        connect_with_attempt(state, attempt.saturating_add(1));
    });
    RECONNECT_TIMER.with(|cell| {
        *cell.borrow_mut() = Some(timeout);
    });
}
