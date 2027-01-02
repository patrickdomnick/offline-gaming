use futures_util::{SinkExt, StreamExt};
use game_cabo::{CaboAction, CaboPhase, CaboPlayerView, TurnStage};
use offline_gaming_server::{ServerConfig, spawn_server_thread, start_server};
use platform_core::{
    AvatarId, ClientMsg, HostCommand, PlayerId, PlayerRole, RoomStatus, RulePreset, RuleValue,
    ServerMsg, SessionToken,
};
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message as WsMsg;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};
use uuid::Uuid;

type WsConn = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        let path = std::env::temp_dir().join(format!("{prefix}-{}", Uuid::new_v4().simple()));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

struct HttpResp {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl HttpResp {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

async fn http_request(port: u16, method: &str, path: &str, body: Option<&str>) -> HttpResp {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("tcp connect");
    let mut req =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    if let Some(payload) = body {
        req.push_str("Content-Type: application/json\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", payload.len()));
        req.push_str("\r\n");
        req.push_str(payload);
    } else {
        req.push_str("\r\n");
    }
    stream.write_all(req.as_bytes()).await.expect("write req");

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.expect("read resp");
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body_part) = text
        .split_once("\r\n\r\n")
        .expect("valid HTTP response delimiter");
    let mut lines = head.lines();
    let status_line = lines.next().expect("status line");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .expect("status code")
        .parse()
        .expect("numeric status");
    let headers = lines
        .filter_map(|line| {
            line.split_once(':')
                .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        })
        .collect();
    HttpResp {
        status,
        headers,
        body: body_part.to_owned(),
    }
}

async fn ws_connect(port: u16) -> WsConn {
    let url = format!("ws://127.0.0.1:{port}/ws");
    let (ws, _) = connect_async(url).await.expect("ws connect");
    ws
}

async fn ws_send(ws: &mut WsConn, msg: &ClientMsg) {
    let text = serde_json::to_string(msg).expect("serialize ClientMsg");
    ws.send(WsMsg::Text(text.into())).await.expect("ws send");
}

async fn ws_recv(ws: &mut WsConn, timeout: Duration) -> ServerMsg {
    let deadline = tokio::time::sleep(timeout);
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => panic!("timed out waiting for ServerMsg after {timeout:?}"),
            frame = ws.next() => {
                match frame.expect("ws stream open").expect("ws frame ok") {
                    WsMsg::Text(txt) => {
                        return serde_json::from_str::<ServerMsg>(txt.as_str())
                            .expect("deserialize ServerMsg");
                    }
                    WsMsg::Ping(_) | WsMsg::Pong(_) => continue,
                    WsMsg::Close(_) => panic!("ws closed unexpectedly"),
                    other => panic!("unexpected ws frame: {other:?}"),
                }
            }
        }
    }
}

async fn ws_recv_until<F>(
    ws: &mut WsConn,
    timeout: Duration,
    mut pred: F,
) -> (ServerMsg, Vec<ServerMsg>)
where
    F: FnMut(&ServerMsg) -> bool,
{
    let start = Instant::now();
    let mut seen = Vec::new();
    loop {
        let elapsed = start.elapsed();
        assert!(
            elapsed < timeout,
            "timed out waiting for matching ServerMsg; seen={seen:?}"
        );
        let msg = ws_recv(ws, timeout - elapsed).await;
        if pred(&msg) {
            return (msg, seen);
        }
        seen.push(msg);
    }
}

fn fixed_one_round_rules() -> BTreeMap<String, RuleValue> {
    let mut rules = game_cabo::CaboRules::default().to_map();
    rules.insert("end_mode".into(), RuleValue::Enum("fixed_rounds".into()));
    rules.insert("fixed_rounds".into(), RuleValue::Int(1));
    rules
}

fn assert_all_face_down_cards_hidden(view: &CaboPlayerView) {
    for p in &view.players {
        for slot in &p.cards {
            if !slot.face_up {
                assert_eq!(
                    slot.value, None,
                    "face-down card leaked for player {}",
                    p.name
                );
            }
        }
    }
}

#[tokio::test]
async fn http_endpoints_spa_fallback_and_preset_persistence() {
    let data = TempDir::new("offline-gaming-http");
    let config = ServerConfig {
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        port: 0,
        room_code: Some("test".into()),
        data_dir: Some(data.path.clone()),
        packs_dir: None,
        web_dir: None,
        enable_mdns: false,
        mdns_hostname: "play".into(),
        bot_delay_ms: 10,
        watch_packs: false,
    };

    let server = start_server(config.clone()).await.expect("start server");
    let port = server.bound_addr.port();

    // Health check
    let health = http_request(port, "GET", "/api/health", None).await;
    assert_eq!(health.status, 200);
    let health_json: serde_json::Value = serde_json::from_str(&health.body).expect("health json");
    assert_eq!(health_json["status"], "ok");
    assert!(
        health_json["games"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("cabo"))
    );

    // Info endpoint
    let info = http_request(port, "GET", "/api/info", None).await;
    assert_eq!(info.status, 200);
    let info_json: serde_json::Value = serde_json::from_str(&info.body).expect("info json");
    assert_eq!(info_json["room_code"], "TEST");
    assert!(info_json["qr_svg"].as_str().unwrap().contains("<svg"));

    // Embedded HTML root and /tv SPA fallback include versioned cache-busting asset URLs.
    let root = http_request(port, "GET", "/", None).await;
    assert_eq!(root.status, 200);
    assert!(root.body.to_ascii_lowercase().contains("offline"));
    assert_eq!(root.header("cache-control"), Some("no-cache"));
    assert!(root.body.contains("href=\"/style.css?v="));
    assert!(root.body.contains("from \"/pkg/client_web.js?v="));
    assert!(
        root.body
            .contains("module_or_path: \"/pkg/client_web_bg.wasm?v=")
    );

    let tv = http_request(port, "GET", "/tv", None).await;
    assert_eq!(tv.status, 200);
    assert!(tv.body.to_ascii_lowercase().contains("offline"));
    assert_eq!(tv.header("cache-control"), Some("no-cache"));

    // Unknown API path returns 404 JSON, not HTML
    let missing_api = http_request(port, "GET", "/api/nope", None).await;
    assert_eq!(missing_api.status, 404);

    // Path traversal blocked
    let traversal = http_request(port, "GET", "/../Cargo.toml", None).await;
    assert_eq!(traversal.status, 400);

    // Built-in preset cannot be deleted
    let del_builtin = http_request(port, "DELETE", "/api/presets/official-2nd-ed", None).await;
    assert_eq!(del_builtin.status, 400);

    // Create custom preset
    let create_body = serde_json::json!({
        "game_id": "cabo",
        "name": "House Blitz",
        "description": "Fast 1-round test preset",
        "values": fixed_one_round_rules(),
    })
    .to_string();
    let created = http_request(port, "POST", "/api/presets", Some(&create_body)).await;
    assert_eq!(created.status, 201, "body={}", created.body);
    let created_preset: RulePreset = serde_json::from_str(&created.body).expect("preset json");
    assert!(!created_preset.built_in);
    assert_eq!(created_preset.name, "House Blitz");

    // Restart server with same data_dir and verify persistence
    server.shutdown().await;
    let server2 = start_server(config).await.expect("restart server");
    let port2 = server2.bound_addr.port();

    let listed = http_request(port2, "GET", "/api/presets", None).await;
    assert_eq!(listed.status, 200);
    let presets: Vec<RulePreset> = serde_json::from_str(&listed.body).expect("presets list");
    assert!(presets.iter().any(|p| p.id == created_preset.id));

    // Delete custom preset
    let del_custom = http_request(
        port2,
        "DELETE",
        &format!("/api/presets/{}", created_preset.id),
        None,
    )
    .await;
    assert_eq!(del_custom.status, 204);

    let listed_after = http_request(port2, "GET", "/api/presets", None).await;
    let presets_after: Vec<RulePreset> =
        serde_json::from_str(&listed_after.body).expect("presets list after delete");
    assert!(!presets_after.iter().any(|p| p.id == created_preset.id));

    server2.shutdown().await;
}

#[tokio::test]
async fn full_multi_client_ws_flow_privacy_reconnect_host_handoff_and_match() {
    let data = TempDir::new("offline-gaming-ws");
    let server = start_server(ServerConfig {
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        port: 0,
        room_code: Some("PLAY".into()),
        data_dir: Some(data.path.clone()),
        packs_dir: None,
        web_dir: None,
        enable_mdns: false,
        mdns_hostname: "play".into(),
        bot_delay_ms: 10,
        watch_packs: false,
    })
    .await
    .expect("start server");
    let port = server.bound_addr.port();

    let mut p1 = ws_connect(port).await;
    let mut p2 = ws_connect(port).await;
    let mut tv = ws_connect(port).await;

    // 1. Phone 1 joins -> automatically Host
    ws_send(
        &mut p1,
        &ClientMsg::Join {
            name: "Alice".into(),
            avatar: AvatarId(0),
            avatar_profile: None,
            session_token: None,
            as_tv: false,
        },
    )
    .await;
    let (w1, _) = ws_recv_until(&mut p1, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::Welcome { .. })
    })
    .await;
    let (p1_id, p1_room) = match w1 {
        ServerMsg::Welcome {
            player_id: Some(id),
            session_token: Some(_),
            is_tv: false,
            room,
            ..
        } => (id, room),
        other => panic!("unexpected welcome for p1: {other:?}"),
    };
    assert!(
        p1_room
            .players
            .iter()
            .find(|p| p.id == p1_id)
            .unwrap()
            .is_host
    );

    // 2. Phone 2 joins -> NOT Host
    ws_send(
        &mut p2,
        &ClientMsg::Join {
            name: "Bob".into(),
            avatar: AvatarId(1),
            avatar_profile: None,
            session_token: None,
            as_tv: false,
        },
    )
    .await;
    let (w2, _) = ws_recv_until(&mut p2, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::Welcome { .. })
    })
    .await;
    let (p2_id, p2_token, p2_room) = match w2 {
        ServerMsg::Welcome {
            player_id: Some(id),
            session_token: Some(tok),
            is_tv: false,
            room,
            ..
        } => (id, tok, room),
        other => panic!("unexpected welcome for p2: {other:?}"),
    };
    assert!(
        !p2_room
            .players
            .iter()
            .find(|p| p.id == p2_id)
            .unwrap()
            .is_host
    );

    // 3. TV joins
    ws_send(
        &mut tv,
        &ClientMsg::Join {
            name: "TV".into(),
            avatar: AvatarId(0),
            avatar_profile: None,
            session_token: None,
            as_tv: true,
        },
    )
    .await;
    let (wtv, _) = ws_recv_until(&mut tv, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::Welcome { is_tv: true, .. })
    })
    .await;
    assert!(matches!(
        wtv,
        ServerMsg::Welcome {
            player_id: None,
            session_token: None,
            is_tv: true,
            ..
        }
    ));

    // 4. Host adds a bot, updates rules, saves & applies custom preset, starts CABO
    ws_send(
        &mut p1,
        &ClientMsg::AddBot {
            name: Some("Robo".into()),
        },
    )
    .await;
    let (room_msg, _) = ws_recv_until(
        &mut p1,
        Duration::from_secs(2),
        |m| matches!(m, ServerMsg::RoomUpdated { room, .. } if room.players.len() == 3),
    )
    .await;
    assert!(
        matches!(room_msg, ServerMsg::RoomUpdated { room, .. } if room.players.iter().any(|p| p.is_bot && p.name == "Robo"))
    );

    assert_eq!(p1_room.selected_game_id, None);
    ws_send(
        &mut p1,
        &ClientMsg::SelectGame {
            game_id: "cabo".into(),
        },
    )
    .await;
    ws_recv_until(&mut p1, Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMsg::RoomUpdated { room, .. } if room.selected_game_id.as_deref() == Some("cabo")
        )
    })
    .await;

    ws_send(
        &mut p1,
        &ClientMsg::UpdateRules {
            rules: fixed_one_round_rules(),
        },
    )
    .await;
    ws_send(
        &mut p1,
        &ClientMsg::SavePreset {
            name: "One Round".into(),
            description: "Quick match".into(),
        },
    )
    .await;
    let (saved_room, _) = ws_recv_until(&mut p1, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::RoomUpdated { presets, .. } if presets.iter().any(|pr| pr.name == "One Round"))
    })
    .await;
    let custom_preset_id = match saved_room {
        ServerMsg::RoomUpdated { presets, .. } => {
            presets
                .into_iter()
                .find(|pr| pr.name == "One Round")
                .unwrap()
                .id
        }
        _ => unreachable!(),
    };
    ws_send(
        &mut p1,
        &ClientMsg::ApplyPreset {
            preset_id: custom_preset_id.clone(),
        },
    )
    .await;
    ws_recv_until(&mut p1, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::RoomUpdated { room, .. } if room.active_preset_id.as_deref() == Some(custom_preset_id.as_str()))
    })
    .await;

    ws_send(&mut p1, &ClientMsg::StartGame).await;
    let (gs1_msg, _) = ws_recv_until(&mut p1, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::GameState { .. })
    })
    .await;
    let view1: CaboPlayerView = match gs1_msg {
        ServerMsg::GameState { view, .. } => serde_json::from_value(view).unwrap(),
        _ => unreachable!(),
    };
    assert_eq!(view1.phase, CaboPhase::InitialPeek);
    assert_all_face_down_cards_hidden(&view1);

    // 5. Verify PrivateReveal goes ONLY to peeking player (never opponent or TV)
    ws_send(
        &mut p1,
        &ClientMsg::GameAction {
            action: serde_json::to_value(CaboAction::InitialPeek { slot_index: 0 }).unwrap(),
        },
    )
    .await;
    let (reveal_msg, _) = ws_recv_until(&mut p1, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::PrivateReveal { cards, .. } if cards.first().is_some_and(|c| c.slot_index == Some(0)))
    })
    .await;
    assert!(matches!(
        reveal_msg,
        ServerMsg::PrivateReveal { cards, .. }
            if cards.len() == 1
                && cards[0].owner_id.as_ref() == Some(&p1_id)
                && cards[0].slot_index == Some(0)
    ));

    // Drain p2 and tv for a brief window and assert NO PrivateReveal arrived.
    let p2_check = drain_for(&mut p2, Duration::from_millis(120)).await;
    assert!(
        !p2_check
            .iter()
            .any(|m| matches!(m, ServerMsg::PrivateReveal { .. })),
        "opponent leaked PrivateReveal: {p2_check:?}"
    );
    for msg in &p2_check {
        if let ServerMsg::GameState { view, .. } = msg {
            let parsed: CaboPlayerView = serde_json::from_value(view.clone()).unwrap();
            assert_all_face_down_cards_hidden(&parsed);
        }
    }

    let tv_check = drain_for(&mut tv, Duration::from_millis(120)).await;
    assert!(
        !tv_check
            .iter()
            .any(|m| matches!(m, ServerMsg::PrivateReveal { .. })),
        "TV leaked PrivateReveal: {tv_check:?}"
    );

    // 6. Late 3rd phone joining mid-game enters as Spectator with viewer_id = None
    let mut p3 = ws_connect(port).await;
    ws_send(
        &mut p3,
        &ClientMsg::Join {
            name: "Cara".into(),
            avatar: AvatarId(2),
            avatar_profile: None,
            session_token: None,
            as_tv: false,
        },
    )
    .await;
    let (w3, _) = ws_recv_until(&mut p3, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::Welcome { .. })
    })
    .await;
    let (p3_id, p3_room) = match w3 {
        ServerMsg::Welcome {
            player_id: Some(id),
            room,
            ..
        } => (id, room),
        other => panic!("unexpected welcome for p3: {other:?}"),
    };
    assert!(p3_room.spectators.iter().any(|s| s.id == p3_id));
    let (p3_gs, _) = ws_recv_until(&mut p3, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::GameState { .. })
    })
    .await;
    if let ServerMsg::GameState { view, .. } = p3_gs {
        let parsed: CaboPlayerView = serde_json::from_value(view).unwrap();
        assert_eq!(parsed.viewer_id, None);
        assert_all_face_down_cards_hidden(&parsed);
    }

    // 7. Bob disconnects and reconnects with session_token -> restores seat, zero PrivateReveal
    p2.close(None).await.expect("close p2");
    ws_recv_until(&mut p1, Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMsg::RoomUpdated { room, .. }
                if room.players.iter().any(|p| p.id == p2_id && !p.connected)
        )
    })
    .await;

    let mut p2_re = ws_connect(port).await;
    ws_send(
        &mut p2_re,
        &ClientMsg::Join {
            name: "WrongName".into(),
            avatar: AvatarId(7),
            avatar_profile: None,
            session_token: Some(p2_token),
            as_tv: false,
        },
    )
    .await;
    let (w2_re, _) = ws_recv_until(&mut p2_re, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::Welcome { .. })
    })
    .await;
    match w2_re {
        ServerMsg::Welcome {
            player_id: Some(id),
            room,
            ..
        } => {
            assert_eq!(id, p2_id);
            let bob = room.players.iter().find(|p| p.id == p2_id).unwrap();
            assert_eq!(bob.name, "Bob");
            assert_eq!(bob.avatar, AvatarId(1));
            assert!(!bob.is_host);
            assert!(bob.connected);
        }
        other => panic!("unexpected reconnect welcome: {other:?}"),
    }
    let re_msgs = drain_for(&mut p2_re, Duration::from_millis(120)).await;
    assert!(
        re_msgs
            .iter()
            .any(|m| matches!(m, ServerMsg::GameState { .. }))
    );
    assert!(
        !re_msgs
            .iter()
            .any(|m| matches!(m, ServerMsg::PrivateReveal { .. }))
    );

    // 8. Host handoff TransferHost: Alice -> Bob
    ws_send(
        &mut p1,
        &ClientMsg::TransferHost {
            target_player_id: p2_id.clone(),
        },
    )
    .await;
    ws_recv_until(&mut p2_re, Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMsg::RoomUpdated { room, .. }
                if room.players.iter().any(|p| p.id == p2_id && p.is_host)
                    && room.players.iter().any(|p| p.id == p1_id && !p.is_host)
        )
    })
    .await;

    // Alice can no longer invoke host-only actions
    ws_send(&mut p1, &ClientMsg::ReturnToLobby).await;
    ws_recv_until(&mut p1, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::Error { .. })
    })
    .await;

    // 9. Replace Alice with a bot mid-game and finish the 1-round CABO match
    ws_send(
        &mut p2_re,
        &ClientMsg::ReplaceWithBot {
            target_player_id: p1_id.clone(),
        },
    )
    .await;
    ws_recv_until(&mut p2_re, Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMsg::RoomUpdated { room, .. }
                if room.players.iter().any(|p| p.id == p1_id && p.is_bot)
        )
    })
    .await;

    // Bob finishes initial peeks + ready (bots auto-peek & ready via bot_loop)
    ws_send(
        &mut p2_re,
        &ClientMsg::GameAction {
            action: serde_json::to_value(CaboAction::InitialPeek { slot_index: 0 }).unwrap(),
        },
    )
    .await;
    ws_send(
        &mut p2_re,
        &ClientMsg::GameAction {
            action: serde_json::to_value(CaboAction::InitialPeek { slot_index: 1 }).unwrap(),
        },
    )
    .await;
    ws_send(
        &mut p2_re,
        &ClientMsg::GameAction {
            action: serde_json::to_value(CaboAction::ConfirmReady).unwrap(),
        },
    )
    .await;

    // Drive Bob's turns until GameOver (bots automatically play all other seats).
    let mut game_over = false;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !game_over && Instant::now() < deadline {
        let msg = ws_recv(&mut p2_re, Duration::from_secs(3)).await;
        if let ServerMsg::GameState { view, .. } = msg {
            let parsed: CaboPlayerView = serde_json::from_value(view).unwrap();
            if parsed.phase == CaboPhase::GameOver {
                game_over = true;
                break;
            }
            if parsed.phase == CaboPhase::Playing && parsed.active_player_id == p2_id {
                let action = match parsed.turn_stage {
                    TurnStage::ChooseAction => {
                        if parsed.cabo_caller_id.is_none() {
                            CaboAction::CallCabo
                        } else {
                            CaboAction::DrawDeck
                        }
                    }
                    TurnStage::DecideDrawnCard => CaboAction::DiscardDrawn,
                    TurnStage::AbilityPeekOwn
                    | TurnStage::AbilitySpyOther
                    | TurnStage::AbilitySwap => CaboAction::SkipAbility,
                    TurnStage::PlaceDiscardCard => CaboAction::ExchangeDiscard {
                        slot_indices: vec![0],
                    },
                };
                ws_send(
                    &mut p2_re,
                    &ClientMsg::GameAction {
                        action: serde_json::to_value(action).unwrap(),
                    },
                )
                .await;
            }
        } else if let ServerMsg::RoomUpdated { room, .. } = msg
            && room.status == RoomStatus::GameOver
        {
            game_over = true;
        }
    }
    assert!(game_over, "match did not reach GameOver in time");

    // 10. Host (Bob) returns to lobby -> Spectator (Cara) promoted to Player!
    ws_send(&mut p2_re, &ClientMsg::ReturnToLobby).await;
    ws_recv_until(&mut p3, Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMsg::RoomUpdated { room, .. }
                if room.status == RoomStatus::Lobby
                    && room.players.iter().any(|p| p.id == p3_id && p.role == PlayerRole::Player)
                    && room.spectators.is_empty()
        )
    })
    .await;

    server.shutdown().await;
}

#[tokio::test]
async fn threaded_server_wrapper_handles_host_commands_and_snapshots() {
    let data = TempDir::new("offline-gaming-threaded");
    let mut server = spawn_server_thread(ServerConfig {
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        port: 0,
        room_code: Some("SYNC".into()),
        data_dir: Some(data.path.clone()),
        packs_dir: None,
        web_dir: None,
        enable_mdns: false,
        mdns_hostname: "play".into(),
        bot_delay_ms: 10,
        watch_packs: false,
    })
    .expect("spawn server thread");

    let initial = server.current_tv_snapshot();
    assert_eq!(initial.room.room_code.as_str(), "SYNC");

    server
        .send_host_command(HostCommand::AddBot {
            name: Some("Alpha".into()),
        })
        .expect("send add bot");

    let mut updated = None;
    for _ in 0..50 {
        if let Some(snap) = server.try_latest_tv_snapshot()
            && snap.room.players.iter().any(|p| p.name == "Alpha")
        {
            updated = Some(snap);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        updated.is_some(),
        "expected updated TvSnapshot with Alpha bot"
    );
    assert!(server.try_recv_sfx().is_some());

    // Confirm remove bot command compiles and succeeds cleanly.
    let bot_id: PlayerId = updated.unwrap().room.players[0].id.clone();
    server
        .send_host_command(HostCommand::RemoveBot { bot_id })
        .expect("send remove bot");

    // Ensure session token type unused warning never happens (also verify round-trip).
    let _tok: SessionToken = SessionToken("abc".into());

    server.shutdown();
}

async fn drain_for(ws: &mut WsConn, duration: Duration) -> Vec<ServerMsg> {
    let mut msgs = Vec::new();
    let deadline = tokio::time::sleep(duration);
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => break,
            frame = ws.next() => {
                match frame {
                    Some(Ok(WsMsg::Text(txt))) => {
                        if let Ok(msg) = serde_json::from_str::<ServerMsg>(txt.as_str()) {
                            msgs.push(msg);
                        }
                    }
                    Some(Ok(WsMsg::Ping(_))) | Some(Ok(WsMsg::Pong(_))) => continue,
                    _ => break,
                }
            }
        }
    }
    msgs
}

struct RawHttpResp {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl RawHttpResp {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

async fn http_request_raw(
    port: u16,
    method: &str,
    path: &str,
    extra_headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> RawHttpResp {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("tcp connect");
    let mut head =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    for (k, v) in extra_headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    if let Some(payload) = body {
        head.push_str(&format!("Content-Length: {}\r\n", payload.len()));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await.expect("write head");
    if let Some(payload) = body {
        stream.write_all(payload).await.expect("write body");
    }

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.expect("read resp");
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("valid HTTP response delimiter");
    let head_str = String::from_utf8_lossy(&raw[..split]);
    let body_bytes = raw[split + 4..].to_vec();
    let mut lines = head_str.lines();
    let status_line = lines.next().expect("status line");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .expect("status code")
        .parse()
        .expect("numeric status");
    let headers = lines
        .filter_map(|line| {
            line.split_once(':')
                .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        })
        .collect();
    RawHttpResp {
        status,
        headers,
        body: body_bytes,
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

/// Builds a header-consistent uncompressed (STORE) `.zip` archive accepted by `zip v9`.
fn build_store_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();

    for &(name, data) in entries {
        let name_bytes = name.as_bytes();
        let crc = crc32(data);
        let size = data.len() as u32;
        let local_offset = out.len() as u32;

        // Local file header (30 bytes + filename)
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // general purpose flags
        out.extend_from_slice(&0u16.to_le_bytes()); // compression method (STORE)
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0x5421u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes()); // compressed size
        out.extend_from_slice(&size.to_le_bytes()); // uncompressed size
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra length
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        // Central directory file header (46 bytes + filename)
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0u16.to_le_bytes()); // general purpose flags
        central.extend_from_slice(&0u16.to_le_bytes()); // compression method (STORE)
        central.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central.extend_from_slice(&0x5421u16.to_le_bytes()); // mod date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra length
        central.extend_from_slice(&0u16.to_le_bytes()); // comment length
        central.extend_from_slice(&0u16.to_le_bytes()); // disk number start
        central.extend_from_slice(&0u16.to_le_bytes()); // internal file attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external file attrs
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    let count = entries.len() as u16;
    out.extend_from_slice(&central);

    // End of central directory record (22 bytes)
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // disk number
    out.extend_from_slice(&0u16.to_le_bytes()); // start disk
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment length
    out
}

/// Valid 1x1 opaque magenta RGB PNG bytes.
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x08, 0xd7, 0x63, 0xf8, 0xcf, 0xc0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xdd, 0x8d, 0xb0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

#[tokio::test]
async fn visual_pack_upload_assets_presets_reload_delete_and_security_guards() {
    let data = TempDir::new("offline-gaming-packs");
    let server = start_server(ServerConfig {
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        port: 0,
        room_code: Some("PACK".into()),
        data_dir: Some(data.path.clone()),
        packs_dir: None,
        web_dir: None,
        enable_mdns: false,
        mdns_hostname: "play".into(),
        bot_delay_ms: 10,
        watch_packs: false,
    })
    .await
    .expect("start server");
    let port = server.bound_addr.port();

    // Connect Alice (Host) and Bob (non-Host)
    let mut alice = ws_connect(port).await;
    ws_send(
        &mut alice,
        &ClientMsg::Join {
            name: "Alice".into(),
            avatar: AvatarId(0),
            avatar_profile: None,
            session_token: None,
            as_tv: false,
        },
    )
    .await;
    let (wa, _) = ws_recv_until(&mut alice, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::Welcome { .. })
    })
    .await;
    let alice_token = match wa {
        ServerMsg::Welcome {
            session_token: Some(tok),
            ..
        } => tok,
        other => panic!("unexpected alice welcome: {other:?}"),
    };

    let mut bob = ws_connect(port).await;
    ws_send(
        &mut bob,
        &ClientMsg::Join {
            name: "Bob".into(),
            avatar: AvatarId(1),
            avatar_profile: None,
            session_token: None,
            as_tv: false,
        },
    )
    .await;
    let (wb, _) = ws_recv_until(&mut bob, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::Welcome { .. })
    })
    .await;
    let bob_token = match wb {
        ServerMsg::Welcome {
            session_token: Some(tok),
            ..
        } => tok,
        other => panic!("unexpected bob welcome: {other:?}"),
    };

    // Valid visual pack with PNG card art, safe SVG, safe CSS, theme, strings, and bundled preset.
    let manifest = serde_json::json!({
        "id": "cyber-test",
        "name": "Cyber Test",
        "author": "QA",
        "version": "1.2.3",
        "description": "Integration test visual pack",
        "game_id": null,
    })
    .to_string();
    let theme = serde_json::json!({
        "accent_primary": "#ff00aa",
        "table_felt": "#0b2239",
        "card_radius_px": 14,
    })
    .to_string();
    let strings = serde_json::json!({
        "game_title": "Cyber Arena",
        "tagline": "Neon offline pack",
    })
    .to_string();
    let preset = serde_json::json!({
        "id": "blitz",
        "game_id": "cabo",
        "name": "Cyber Blitz",
        "description": "Bundled 1-round pack preset",
        "built_in": false,
        "values": fixed_one_round_rules(),
    })
    .to_string();
    let safe_svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><circle cx="4" cy="4" r="3" fill="#ff00aa"/></svg>"##;
    let safe_css = b":root { --accent-color: #ff00aa; }";

    let valid_zip = build_store_zip(&[
        ("pack.json", manifest.as_bytes()),
        ("cards/back.png", TINY_PNG),
        ("cards/badge.svg", safe_svg),
        ("theme.json", theme.as_bytes()),
        ("strings.json", strings.as_bytes()),
        ("theme.css", safe_css),
        ("presets/blitz.json", preset.as_bytes()),
    ]);

    // 1. Missing and non-host X-Session-Token must return 403 on all mutating pack endpoints.
    for (method, path, body) in [
        ("POST", "/api/packs/import", Some(valid_zip.as_slice())),
        ("POST", "/api/packs/reload", None),
        ("DELETE", "/api/packs/cyber-test", None),
    ] {
        let missing = http_request_raw(port, method, path, &[], body).await;
        assert_eq!(
            missing.status, 403,
            "missing token for {method} {path} should return 403"
        );
        let non_host = http_request_raw(
            port,
            method,
            path,
            &[("X-Session-Token", bob_token.as_str())],
            body,
        )
        .await;
        assert_eq!(
            non_host.status, 403,
            "non-host token for {method} {path} should return 403"
        );
    }

    // 2. Host uploads valid pack zip -> 201 Created, listed in GET /api/packs, preset exposed.
    let import_resp = http_request_raw(
        port,
        "POST",
        "/api/packs/import",
        &[
            ("X-Session-Token", alice_token.as_str()),
            ("Content-Type", "application/zip"),
        ],
        Some(&valid_zip),
    )
    .await;
    assert_eq!(
        import_resp.status,
        201,
        "import body={}",
        String::from_utf8_lossy(&import_resp.body)
    );
    let summary: serde_json::Value =
        serde_json::from_slice(&import_resp.body).expect("pack summary json");
    assert_eq!(summary["id"], "cyber-test");
    assert_eq!(summary["cards"]["back"], "/packs/cyber-test/cards/back.png");
    assert!(
        summary["preset_ids"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("pack-cyber-test-blitz"))
    );

    ws_recv_until(&mut alice, Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMsg::RoomUpdated { visual_packs, .. }
                if visual_packs.iter().any(|p| p.id == "cyber-test")
        )
    })
    .await;

    let list_resp = http_request_raw(port, "GET", "/api/packs", &[], None).await;
    assert_eq!(list_resp.status, 200);
    let listed: serde_json::Value =
        serde_json::from_slice(&list_resp.body).expect("packs list json");
    assert!(
        listed
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "cyber-test")
    );

    // 3. Asset serving returns exact PNG bytes with nosniff + no-cache headers.
    let asset_resp =
        http_request_raw(port, "GET", "/packs/cyber-test/cards/back.png", &[], None).await;
    assert_eq!(asset_resp.status, 200);
    assert_eq!(asset_resp.header("content-type"), Some("image/png"));
    assert_eq!(asset_resp.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(asset_resp.header("cache-control"), Some("no-cache"));
    assert_eq!(asset_resp.body, TINY_PNG);

    // 4. Pack-bundled preset appears in GET /api/presets.
    let presets_resp = http_request_raw(port, "GET", "/api/presets", &[], None).await;
    assert_eq!(presets_resp.status, 200);
    let presets: Vec<RulePreset> =
        serde_json::from_slice(&presets_resp.body).expect("presets json");
    assert!(
        presets
            .iter()
            .any(|p| p.id == "pack-cyber-test-blitz" && p.name == "Cyber Blitz" && p.built_in),
        "expected pack-bundled preset in {presets:?}"
    );

    // 5. Reload packs with Host token returns 200 OK.
    let reload_resp = http_request_raw(
        port,
        "POST",
        "/api/packs/reload",
        &[("X-Session-Token", alice_token.as_str())],
        None,
    )
    .await;
    assert_eq!(reload_resp.status, 200);
    let reloaded: serde_json::Value =
        serde_json::from_slice(&reload_resp.body).expect("reloaded packs json");
    assert!(
        reloaded
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "cyber-test")
    );

    // 6. Malicious / invalid pack archives must return 400 Bad Request.
    let bad_manifest = serde_json::json!({
        "id": "evil-test",
        "name": "Evil Test",
    })
    .to_string();
    type ZipCase<'a> = (&'a str, &'a [(&'a str, &'a [u8])]);
    let malicious_cases: &[ZipCase<'_>] = &[
        (
            "path traversal",
            &[
                ("pack.json", bad_manifest.as_bytes()),
                ("../evil.png", TINY_PNG),
            ],
        ),
        (
            "svg script tag",
            &[
                ("pack.json", bad_manifest.as_bytes()),
                (
                    "cards/xss.svg",
                    br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#,
                ),
            ],
        ),
        (
            "svg onload handler",
            &[
                ("pack.json", bad_manifest.as_bytes()),
                (
                    "cards/onload.svg",
                    br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"></svg>"#,
                ),
            ],
        ),
        (
            "css external https url",
            &[
                ("pack.json", bad_manifest.as_bytes()),
                (
                    "theme.css",
                    b"body { background: url(https://evil.example/bg.png); }",
                ),
            ],
        ),
        (
            "css @import",
            &[
                ("pack.json", bad_manifest.as_bytes()),
                ("theme.css", b"@import \"remote.css\";"),
            ],
        ),
    ];
    for (label, entries) in malicious_cases {
        let zip_bytes = build_store_zip(entries);
        let resp = http_request_raw(
            port,
            "POST",
            "/api/packs/import",
            &[
                ("X-Session-Token", alice_token.as_str()),
                ("Content-Type", "application/zip"),
            ],
            Some(&zip_bytes),
        )
        .await;
        assert_eq!(
            resp.status,
            400,
            "case '{label}' should return 400, got {} body={}",
            resp.status,
            String::from_utf8_lossy(&resp.body)
        );
    }

    // 7. Host deletes pack -> 204 No Content and disappears from API & asset routes & presets.
    let del_resp = http_request_raw(
        port,
        "DELETE",
        "/api/packs/cyber-test",
        &[("X-Session-Token", alice_token.as_str())],
        None,
    )
    .await;
    assert_eq!(del_resp.status, 204);

    let list_after = http_request_raw(port, "GET", "/api/packs", &[], None).await;
    let listed_after: serde_json::Value =
        serde_json::from_slice(&list_after.body).expect("packs list after delete");
    assert!(
        !listed_after
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "cyber-test")
    );
    let gone_asset =
        http_request_raw(port, "GET", "/packs/cyber-test/cards/back.png", &[], None).await;
    assert_eq!(gone_asset.status, 404);
    let presets_after_resp = http_request_raw(port, "GET", "/api/presets", &[], None).await;
    let presets_after: Vec<RulePreset> =
        serde_json::from_slice(&presets_after_resp.body).expect("presets after delete");
    assert!(
        !presets_after
            .iter()
            .any(|p| p.id == "pack-cyber-test-blitz")
    );

    server.shutdown().await;
}

#[tokio::test]
async fn room_capacity_spectator_demotion_and_promotion() {
    let data = TempDir::new("offline-gaming-cap");
    let server = start_server(ServerConfig {
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        port: 0,
        room_code: Some("CAPS".into()),
        data_dir: Some(data.path.clone()),
        packs_dir: None,
        web_dir: None,
        enable_mdns: false,
        mdns_hostname: "play".into(),
        bot_delay_ms: 10,
        watch_packs: false,
    })
    .await
    .expect("start server");
    let port = server.bound_addr.port();

    // Verify all 8 games are registered in /api/health.
    let health = http_request(port, "GET", "/api/health", None).await;
    assert_eq!(health.status, 200);
    let health_json: serde_json::Value = serde_json::from_str(&health.body).expect("health json");
    let games = health_json["games"].as_array().expect("games array");
    for expected in [
        "cabo",
        "uno",
        "flip7",
        "flip7-vengeance",
        "nope",
        "skyjo",
        "exploding-kittens",
        "wizard",
    ] {
        assert!(
            games.contains(&serde_json::json!(expected)),
            "missing game '{expected}' in {games:?}"
        );
    }

    // Join 5 humans while selecting UNO (max 8 seats).
    let mut clients = Vec::new();
    let mut player_ids = Vec::new();
    for (idx, name) in ["Alice", "Bob", "Cara", "Dan", "Eve"]
        .into_iter()
        .enumerate()
    {
        let mut ws = ws_connect(port).await;
        ws_send(
            &mut ws,
            &ClientMsg::Join {
                name: name.into(),
                avatar: AvatarId(idx as u8),
                avatar_profile: None,
                session_token: None,
                as_tv: false,
            },
        )
        .await;
        let (welcome, _) = ws_recv_until(&mut ws, Duration::from_secs(2), |m| {
            matches!(m, ServerMsg::Welcome { .. })
        })
        .await;
        let pid = match welcome {
            ServerMsg::Welcome {
                player_id: Some(id),
                ..
            } => id,
            other => panic!("unexpected welcome for {name}: {other:?}"),
        };
        if idx == 0 {
            // Host switches to UNO (max 8 players) before adding bots so seat 5+ work.
            ws_send(
                &mut ws,
                &ClientMsg::SelectGame {
                    game_id: "uno".into(),
                },
            )
            .await;
            ws_recv_until(&mut ws, Duration::from_secs(2), |m| {
                matches!(
                    m,
                    ServerMsg::RoomUpdated { room, .. } if room.selected_game_id.as_deref() == Some("uno")
                )
            })
            .await;
        }
        player_ids.push(pid);
        clients.push(ws);
    }

    let alice_id = player_ids[0].clone();
    let eve_id = player_ids[4].clone();

    // Add 3 bots -> 5 humans + 3 bots = 8 active seats in UNO.
    for bot_name in ["BotA", "BotB", "BotC"] {
        ws_send(
            &mut clients[0],
            &ClientMsg::AddBot {
                name: Some(bot_name.into()),
            },
        )
        .await;
    }
    ws_recv_until(&mut clients[0], Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMsg::RoomUpdated { room, .. }
                if room.players.len() == 8 && room.spectators.is_empty()
        )
    })
    .await;

    // 9th seat (4th bot) must be rejected while room is full at 8 players.
    ws_send(
        &mut clients[0],
        &ClientMsg::AddBot {
            name: Some("BotOverflow".into()),
        },
    )
    .await;
    ws_recv_until(
        &mut clients[0],
        Duration::from_secs(2),
        |m| matches!(m, ServerMsg::Error { message } if message.contains("full")),
    )
    .await;

    // Switch game to CABO (max 4 players): all 3 bots trimmed first, then excess non-host human (Eve) demoted to Spectator.
    ws_send(
        &mut clients[0],
        &ClientMsg::SelectGame {
            game_id: "cabo".into(),
        },
    )
    .await;
    let (cabo_msg, _) = ws_recv_until(&mut clients[0], Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMsg::RoomUpdated { room, .. } if room.selected_game_id.as_deref() == Some("cabo")
        )
    })
    .await;
    if let ServerMsg::RoomUpdated { room, .. } = cabo_msg {
        assert_eq!(room.players.len(), 4);
        assert!(
            room.players.iter().all(|p| !p.is_bot),
            "expected all excess bots trimmed before demoting humans: {:?}",
            room.players
        );
        assert!(
            room.players.iter().any(|p| p.id == alice_id && p.is_host),
            "expected Host Alice kept active"
        );
        assert_eq!(room.spectators.len(), 1);
        assert_eq!(room.spectators[0].id, eve_id);
        assert_eq!(room.spectators[0].role, PlayerRole::Spectator);
    } else {
        unreachable!();
    }

    // Switch back to UNO (max 8) in Lobby -> waiting Spectator (Eve) promoted back into an active seat!
    ws_send(
        &mut clients[0],
        &ClientMsg::SelectGame {
            game_id: "uno".into(),
        },
    )
    .await;
    let (uno_back, _) = ws_recv_until(&mut clients[4], Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMsg::RoomUpdated { room, .. }
                if room.selected_game_id.as_deref() == Some("uno")
                    && room.players.len() == 5
                    && room.spectators.is_empty()
        )
    })
    .await;
    if let ServerMsg::RoomUpdated { room, .. } = uno_back {
        assert!(
            room.players
                .iter()
                .any(|p| p.id == eve_id && p.role == PlayerRole::Player)
        );
    } else {
        unreachable!();
    }

    server.shutdown().await;
}

async fn http_raw_bytes(
    port: u16,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: &[u8],
) -> (u16, Vec<(String, String)>, Vec<u8>) {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("tcp connect");
    let mut req =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    if let Some(tok) = token {
        req.push_str(&format!("X-Session-Token: {tok}\r\n"));
    }
    if !body.is_empty() {
        req.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await.expect("write head");
    if !body.is_empty() {
        stream.write_all(body).await.expect("write body");
    }
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.expect("read resp");
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("valid HTTP delimiter");
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let body_bytes = raw[split + 4..].to_vec();
    let mut lines = head.lines();
    let status: u16 = lines
        .next()
        .expect("status line")
        .split_whitespace()
        .nth(1)
        .expect("status code")
        .parse()
        .expect("numeric status");
    let headers = lines
        .filter_map(|line| {
            line.split_once(':')
                .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned()))
        })
        .collect();
    (status, headers, body_bytes)
}

#[tokio::test]
async fn main_menu_clear_game_and_avatar_photo_api() {
    let data = TempDir::new("offline-gaming-menu-avatar");
    let server = start_server(ServerConfig {
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        port: 0,
        room_code: Some("MENU".into()),
        data_dir: Some(data.path.clone()),
        packs_dir: None,
        web_dir: None,
        enable_mdns: false,
        mdns_hostname: "play".into(),
        bot_delay_ms: 10,
        watch_packs: false,
    })
    .await
    .expect("start server");
    let port = server.bound_addr.port();

    // Room starts with no game preselected and 8-seat capacity.
    let info_resp = http_request(port, "GET", "/api/info", None).await;
    assert_eq!(info_resp.status, 200);
    let info: serde_json::Value = serde_json::from_str(&info_resp.body).unwrap();
    assert!(info["room"]["selected_game_id"].is_null());

    // Host joins with a spoofed photo_url — server must strip it and clamp indices.
    let mut host = ws_connect(port).await;
    let spoofed = platform_core::PlayerAvatar {
        head_shape: 99,
        base_color: "#11aa22".into(),
        body_color: "not-a-hex".into(),
        head_color: "#ffddaa".into(),
        hat: 20,
        eyes: 12,
        glasses: 9,
        hair: 11,
        photo_url: Some("https://evil.example/tracker.png".into()),
    };
    ws_send(
        &mut host,
        &ClientMsg::Join {
            name: "Host".into(),
            avatar: AvatarId(0),
            avatar_profile: Some(spoofed),
            session_token: None,
            as_tv: false,
        },
    )
    .await;
    let (welcome, _) = ws_recv_until(&mut host, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::Welcome { .. })
    })
    .await;
    let (host_id, host_token) = match welcome {
        ServerMsg::Welcome {
            player_id: Some(id),
            session_token: Some(tok),
            room,
            ..
        } => {
            let prof = &room.players[0].avatar_profile;
            assert!(prof.photo_url.is_none());
            assert_eq!(prof.base_color, "#11AA22");
            assert!(prof.head_shape < platform_core::PlayerAvatar::HEAD_SHAPE_COUNT);
            assert!(prof.hat < platform_core::PlayerAvatar::HAT_COUNT);
            assert!(prof.body_color.starts_with('#'));
            (id, tok)
        }
        other => panic!("unexpected welcome: {other:?}"),
    };

    // Starting or updating rules before picking a game is rejected.
    ws_send(&mut host, &ClientMsg::StartGame).await;
    ws_recv_until(
        &mut host,
        Duration::from_secs(2),
        |m| matches!(m, ServerMsg::Error { message } if message.contains("select a game")),
    )
    .await;

    // Select CABO, then ClearSelectedGame returns to None.
    ws_send(
        &mut host,
        &ClientMsg::SelectGame {
            game_id: "cabo".into(),
        },
    )
    .await;
    ws_recv_until(&mut host, Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMsg::RoomUpdated { room, .. } if room.selected_game_id.as_deref() == Some("cabo")
        )
    })
    .await;
    ws_send(&mut host, &ClientMsg::ClearSelectedGame).await;
    ws_recv_until(&mut host, Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMsg::RoomUpdated { room, .. } if room.selected_game_id.is_none()
        )
    })
    .await;

    // Avatar photo API rejects invalid bytes & missing token.
    let (bad_status, _, _) = http_raw_bytes(
        port,
        "POST",
        "/api/avatar-photo",
        Some(host_token.as_str()),
        b"not-an-image",
    )
    .await;
    assert_eq!(bad_status, 400);

    let (unauth_status, _, _) = http_raw_bytes(
        port,
        "POST",
        "/api/avatar-photo",
        None,
        b"\x89PNG\r\n\x1a\nfake",
    )
    .await;
    assert_eq!(unauth_status, 401);

    // Valid minimal PNG upload succeeds, serves with nosniff + no-cache, and deletes cleanly.
    let png_bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01".to_vec();
    let (up_status, _, up_body) = http_raw_bytes(
        port,
        "POST",
        "/api/avatar-photo",
        Some(host_token.as_str()),
        &png_bytes,
    )
    .await;
    assert_eq!(up_status, 201);
    let up_json: serde_json::Value = serde_json::from_slice(&up_body).unwrap();
    let photo_url = up_json["photo_url"].as_str().unwrap();
    assert!(photo_url.starts_with(&format!("/api/avatars/{}", host_id.as_str())));

    let (get_status, get_headers, get_body) =
        http_raw_bytes(port, "GET", photo_url, None, &[]).await;
    assert_eq!(get_status, 200);
    assert!(
        get_headers
            .iter()
            .any(|(k, v)| k == "x-content-type-options" && v == "nosniff")
    );
    assert_eq!(get_body, png_bytes);

    let (del_status, _, _) = http_raw_bytes(
        port,
        "DELETE",
        "/api/avatar-photo",
        Some(host_token.as_str()),
        &[],
    )
    .await;
    assert_eq!(del_status, 204);

    let (gone_status, _, _) = http_raw_bytes(
        port,
        "GET",
        &format!("/api/avatars/{}", host_id.as_str()),
        None,
        &[],
    )
    .await;
    assert_eq!(gone_status, 404);

    server.shutdown().await;
}

#[tokio::test]
async fn combine_players_merges_seats_and_rebinds_secondary_socket() {
    let data = TempDir::new("offline-gaming-combine");
    let server = start_server(ServerConfig {
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        port: 0,
        room_code: Some("MERG".into()),
        data_dir: Some(data.path.clone()),
        packs_dir: None,
        web_dir: None,
        enable_mdns: false,
        mdns_hostname: "play".into(),
        bot_delay_ms: 10,
        watch_packs: false,
    })
    .await
    .expect("start server");
    let port = server.bound_addr.port();

    let mut alice = ws_connect(port).await;
    ws_send(
        &mut alice,
        &ClientMsg::Join {
            name: "Alice".into(),
            avatar: AvatarId(0),
            avatar_profile: None,
            session_token: None,
            as_tv: false,
        },
    )
    .await;
    let (wa, _) = ws_recv_until(&mut alice, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::Welcome { .. })
    })
    .await;
    let alice_id = match wa {
        ServerMsg::Welcome {
            player_id: Some(id),
            ..
        } => id,
        other => panic!("unexpected alice welcome: {other:?}"),
    };

    let mut bob = ws_connect(port).await;
    ws_send(
        &mut bob,
        &ClientMsg::Join {
            name: "Bob".into(),
            avatar: AvatarId(1),
            avatar_profile: None,
            session_token: None,
            as_tv: false,
        },
    )
    .await;
    let (wb, _) = ws_recv_until(&mut bob, Duration::from_secs(2), |m| {
        matches!(m, ServerMsg::Welcome { .. })
    })
    .await;
    let bob_id = match wb {
        ServerMsg::Welcome {
            player_id: Some(id),
            ..
        } => id,
        other => panic!("unexpected bob welcome: {other:?}"),
    };

    // Host combines Bob into Alice -> single seat "Alice & Bob", Bob's socket receives Welcome for Alice's ID.
    ws_send(
        &mut alice,
        &ClientMsg::CombinePlayers {
            primary_player_id: alice_id.clone(),
            secondary_player_id: bob_id.clone(),
        },
    )
    .await;
    let (bob_rebound, _) = ws_recv_until(&mut bob, Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMsg::Welcome {
                player_id: Some(pid),
                ..
            } if pid == &alice_id
        )
    })
    .await;
    match bob_rebound {
        ServerMsg::Welcome { room, .. } => {
            assert_eq!(room.players.len(), 1);
            assert_eq!(room.players[0].id, alice_id);
            assert_eq!(room.players[0].name, "Alice & Bob");
            assert!(room.players[0].is_host);
        }
        _ => unreachable!(),
    }

    // Disconnecting Bob's shared socket leaves Alice's seat connected.
    bob.close(None).await.expect("close bob");
    tokio::time::sleep(Duration::from_millis(80)).await;
    let info_resp = http_request(port, "GET", "/api/info", None).await;
    let info: serde_json::Value = serde_json::from_str(&info_resp.body).unwrap();
    assert_eq!(info["room"]["players"].as_array().unwrap().len(), 1);
    assert_eq!(info["room"]["players"][0]["connected"], true);

    server.shutdown().await;
}

#[tokio::test]
async fn resume_by_token_and_denied_for_stale_token() {
    let data = TempDir::new("offline-gaming-resume");
    let config = ServerConfig {
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        port: 0,
        room_code: Some("RESM".into()),
        data_dir: Some(data.path.clone()),
        packs_dir: None,
        web_dir: None,
        enable_mdns: false,
        mdns_hostname: "play".into(),
        bot_delay_ms: 10,
        watch_packs: false,
    };

    let server = start_server(config).await.expect("start server");
    let port = server.bound_addr.port();

    // Stale token gets ResumeDenied without creating a player.
    let mut probe = ws_connect(port).await;
    ws_send(
        &mut probe,
        &ClientMsg::Resume {
            session_token: Some(SessionToken("stale-token-does-not-exist".into())),
        },
    )
    .await;
    assert!(matches!(
        ws_recv(&mut probe, Duration::from_secs(2)).await,
        ServerMsg::ResumeDenied
    ));
    let info_resp = http_request(port, "GET", "/api/info", None).await;
    let info: serde_json::Value = serde_json::from_str(&info_resp.body).unwrap();
    assert_eq!(info["room"]["players"].as_array().unwrap().len(), 0);
    probe.close(None).await.expect("close probe");

    // Alice joins, gets token, and resumes cleanly from a second socket.
    let mut alice = ws_connect(port).await;
    ws_send(
        &mut alice,
        &ClientMsg::Join {
            name: "Alice".into(),
            avatar: AvatarId(0),
            avatar_profile: None,
            session_token: None,
            as_tv: false,
        },
    )
    .await;
    let (alice_id, alice_tok) = match ws_recv(&mut alice, Duration::from_secs(2)).await {
        ServerMsg::Welcome {
            player_id: Some(pid),
            session_token: Some(tok),
            ..
        } => (pid, tok),
        other => panic!("unexpected welcome: {other:?}"),
    };

    let mut tab2 = ws_connect(port).await;
    ws_send(
        &mut tab2,
        &ClientMsg::Resume {
            session_token: Some(alice_tok),
        },
    )
    .await;
    match ws_recv(&mut tab2, Duration::from_secs(2)).await {
        ServerMsg::Welcome {
            player_id: Some(pid),
            room,
            ..
        } => {
            assert_eq!(pid, alice_id);
            assert_eq!(room.players.len(), 1);
        }
        other => panic!("unexpected resume welcome: {other:?}"),
    }

    // Closing tab1 leaves Alice connected via tab2.
    alice.close(None).await.expect("close alice");
    tokio::time::sleep(Duration::from_millis(80)).await;
    let info_resp = http_request(port, "GET", "/api/info", None).await;
    let info: serde_json::Value = serde_json::from_str(&info_resp.body).unwrap();
    assert_eq!(info["room"]["players"].as_array().unwrap().len(), 1);
    assert_eq!(info["room"]["players"][0]["connected"], true);

    server.shutdown().await;
}
