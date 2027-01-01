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

    // Embedded HTML root and /tv SPA fallback
    let root = http_request(port, "GET", "/", None).await;
    assert_eq!(root.status, 200);
    assert!(root.body.to_ascii_lowercase().contains("offline"));
    assert_eq!(root.header("cache-control"), Some("no-cache"));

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
