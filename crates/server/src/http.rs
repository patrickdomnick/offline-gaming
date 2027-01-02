use crate::packs::{MAX_PACK_ZIP_BYTES, PackError};
use crate::presets::PresetError;
use crate::room::RoomController;
use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use platform_core::{ClientMsg, RuleValue};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::{Component, PathBuf};
use tower_http::compression::CompressionLayer;
use tower_http::cors::{AllowOrigin, CorsLayer};

#[derive(RustEmbed)]
#[folder = "web-dist/"]
struct WebAssets;

#[derive(Clone)]
pub struct AppState {
    pub room: RoomController,
    pub web_dir: Option<PathBuf>,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    version: &'static str,
    games: Vec<String>,
}

#[derive(Serialize)]
struct ApiError {
    error: String,
}

#[derive(Deserialize)]
struct CreatePresetRequest {
    game_id: String,
    name: String,
    #[serde(default)]
    description: String,
    values: BTreeMap<String, RuleValue>,
}

pub fn build_router(room: RoomController, web_dir: Option<PathBuf>) -> Router {
    let canonical_web_dir = web_dir.and_then(|dir| match dir.canonicalize() {
        Ok(canon) => {
            tracing::info!(dir = %canon.display(), "Serving web assets from runtime override directory");
            Some(canon)
        }
        Err(err) => {
            tracing::warn!(dir = %dir.display(), error = %err, "Failed to resolve --web-dir; falling back to embedded assets");
            None
        }
    });

    let state = AppState {
        room,
        web_dir: canonical_web_dir,
    };

    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin: &HeaderValue, _req| {
            origin.to_str().is_ok_and(is_local_lan_origin)
        }))
        .allow_methods([Method::GET, Method::POST, Method::DELETE, Method::OPTIONS])
        .allow_headers([
            header::CONTENT_TYPE,
            HeaderName::from_static("x-session-token"),
        ]);

    Router::new()
        .route("/api/health", get(health_handler))
        .route("/api/info", get(info_handler))
        .route("/api/presets", get(list_presets_handler))
        .route("/api/presets", post(create_preset_handler))
        .route("/api/presets/{id}", delete(delete_preset_handler))
        .route(
            "/api/avatar-photo",
            post(upload_avatar_photo_handler)
                .layer(DefaultBodyLimit::max(crate::room::MAX_AVATAR_PHOTO_BYTES)),
        )
        .route("/api/avatar-photo", delete(delete_avatar_photo_handler))
        .route("/api/avatars/{player_id}", get(get_avatar_photo_handler))
        .route("/api/packs", get(list_packs_handler))
        .route(
            "/api/packs/import",
            post(import_pack_handler).layer(DefaultBodyLimit::max(MAX_PACK_ZIP_BYTES)),
        )
        .route("/api/packs/reload", post(reload_packs_handler))
        .route("/api/packs/{id}", delete(delete_pack_handler))
        .route("/packs/{id}/{*asset}", get(pack_asset_handler))
        .route("/ws", get(ws_upgrade_handler))
        .fallback(static_handler)
        .layer(CompressionLayer::new())
        .layer(cors)
        .with_state(state)
}

async fn health_handler(State(state): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        games: state.room.game_ids(),
    })
}

async fn info_handler(State(state): State<AppState>) -> impl IntoResponse {
    Json(state.room.info_payload())
}

async fn list_presets_handler(State(state): State<AppState>) -> impl IntoResponse {
    Json(state.room.all_presets())
}

async fn create_preset_handler(
    State(state): State<AppState>,
    Json(req): Json<CreatePresetRequest>,
) -> Response {
    match state
        .room
        .create_preset_http(&req.game_id, req.name, req.description, req.values)
    {
        Ok(preset) => (StatusCode::CREATED, Json(preset)).into_response(),
        Err(PresetError::Invalid(msg)) => {
            (StatusCode::BAD_REQUEST, Json(ApiError { error: msg })).into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: err.to_string(),
            }),
        )
            .into_response(),
    }
}

async fn delete_preset_handler(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.room.delete_preset_http(&id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(PresetError::CannotDeleteBuiltIn) => (
            StatusCode::BAD_REQUEST,
            Json(ApiError {
                error: PresetError::CannotDeleteBuiltIn.to_string(),
            }),
        )
            .into_response(),
        Err(PresetError::NotFound(missing)) => (
            StatusCode::NOT_FOUND,
            Json(ApiError {
                error: PresetError::NotFound(missing).to_string(),
            }),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: err.to_string(),
            }),
        )
            .into_response(),
    }
}

fn require_host_header(state: &AppState, headers: &axum::http::HeaderMap) -> Result<(), Response> {
    let token = headers
        .get("x-session-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if state.room.is_host_session_token(token) {
        Ok(())
    } else {
        Err((
            StatusCode::FORBIDDEN,
            Json(ApiError {
                error: "only the current room host can manage visual packs".to_owned(),
            }),
        )
            .into_response())
    }
}

async fn upload_avatar_photo_handler(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    let token = headers
        .get("x-session-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    match state.room.set_avatar_photo_by_token(token, body.to_vec()) {
        Ok(photo_url) => (
            StatusCode::CREATED,
            Json(serde_json::json!({ "photo_url": photo_url })),
        )
            .into_response(),
        Err((status, error)) => (status, Json(ApiError { error })).into_response(),
    }
}

async fn delete_avatar_photo_handler(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Response {
    let token = headers
        .get("x-session-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    match state.room.clear_avatar_photo_by_token(token) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err((status, error)) => (status, Json(ApiError { error })).into_response(),
    }
}

async fn get_avatar_photo_handler(
    State(state): State<AppState>,
    Path(player_id): Path<String>,
) -> Response {
    let pid = platform_core::PlayerId(player_id);
    let Some((bytes, content_type)) = state.room.read_avatar_photo(&pid) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-cache")),
            (
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            ),
        ],
        bytes,
    )
        .into_response()
}

async fn list_packs_handler(State(state): State<AppState>) -> impl IntoResponse {
    Json(state.room.list_visual_packs())
}

async fn import_pack_handler(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(resp) = require_host_header(&state, &headers) {
        return resp;
    }
    match state.room.import_visual_pack_zip(&body) {
        Ok(summary) => (StatusCode::CREATED, Json(summary)).into_response(),
        Err(err) => pack_error_response(err),
    }
}

async fn reload_packs_handler(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Response {
    if let Err(resp) = require_host_header(&state, &headers) {
        return resp;
    }
    match state.room.reload_visual_packs_http() {
        Ok(summaries) => (StatusCode::OK, Json(summaries)).into_response(),
        Err(err) => pack_error_response(err),
    }
}

async fn delete_pack_handler(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(resp) = require_host_header(&state, &headers) {
        return resp;
    }
    match state.room.delete_visual_pack_http(&id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => pack_error_response(err),
    }
}

async fn pack_asset_handler(
    State(state): State<AppState>,
    Path((pack_id, asset)): Path<(String, String)>,
) -> Response {
    let Some((bytes, content_type)) = state.room.read_pack_asset(&pack_id, &asset) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-cache")),
            (
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            ),
        ],
        bytes,
    )
        .into_response()
}

fn pack_error_response(err: PackError) -> Response {
    let status = match &err {
        PackError::Invalid(_) => StatusCode::BAD_REQUEST,
        PackError::NotFound(_) => StatusCode::NOT_FOUND,
        PackError::TooLarge(_) => StatusCode::PAYLOAD_TOO_LARGE,
        PackError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (
        status,
        Json(ApiError {
            error: err.to_string(),
        }),
    )
        .into_response()
}

async fn ws_upgrade_handler(
    ws: WebSocketUpgrade,
    axum::extract::ConnectInfo(peer_addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    let peer_ip = peer_addr.ip().to_canonical();
    ws.on_upgrade(move |socket| handle_ws_socket(socket, state.room, Some(peer_ip)))
}

async fn handle_ws_socket(socket: WebSocket, room: RoomController, peer_ip: Option<IpAddr>) {
    let (conn_id, mut rx) = room.register_connection_with_ip(peer_ip);
    let (mut sender, mut receiver) = socket.split();

    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            let Ok(text) = serde_json::to_string(&msg) else {
                continue;
            };
            if sender.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });

    while let Some(incoming) = receiver.next().await {
        let Ok(msg) = incoming else {
            break;
        };
        match msg {
            Message::Text(text) => match serde_json::from_str::<ClientMsg>(text.as_str()) {
                Ok(client_msg) => room.handle_client_msg(conn_id, client_msg),
                Err(err) => {
                    tracing::debug!(conn_id, error = %err, "Invalid ClientMsg JSON");
                    room.send_parse_error(conn_id, format!("invalid message: {err}"));
                }
            },
            Message::Close(_) => break,
            Message::Ping(_) | Message::Pong(_) | Message::Binary(_) => {}
        }
    }

    writer.abort();
    let _ = writer.await;
    room.unregister_connection(conn_id);
}

async fn static_handler(State(state): State<AppState>, uri: Uri) -> Response {
    let raw_path = uri.path();
    if raw_path.starts_with("/api/") || raw_path == "/api" {
        return (
            StatusCode::NOT_FOUND,
            Json(ApiError {
                error: "endpoint not found".to_owned(),
            }),
        )
            .into_response();
    }

    let trimmed = raw_path.trim_start_matches('/');
    if trimmed.contains('\0') {
        return StatusCode::BAD_REQUEST.into_response();
    }

    let rel_path = if trimmed.is_empty() {
        "index.html"
    } else {
        trimmed
    };

    if is_unsafe_relative_path(rel_path) {
        return StatusCode::BAD_REQUEST.into_response();
    }

    if let Some((bytes, content_type, cache_control)) =
        load_asset(state.web_dir.as_deref(), rel_path)
    {
        let out_bytes = if rel_path == "index.html" {
            let version_tag = format!("{}-{}", env!("CARGO_PKG_VERSION"), state.room.room_code());
            stamp_index_html_asset_versions(bytes, &version_tag)
        } else {
            bytes
        };
        return build_asset_response(out_bytes, content_type, cache_control);
    }

    // SPA fallback for /tv and extensionless HTML routes.
    let last_segment = rel_path.rsplit('/').next().unwrap_or("");
    let is_spa_route = rel_path == "tv" || rel_path == "tv/" || !last_segment.contains('.');
    if is_spa_route
        && let Some((bytes, content_type, _)) = load_asset(state.web_dir.as_deref(), "index.html")
    {
        let version_tag = format!("{}-{}", env!("CARGO_PKG_VERSION"), state.room.room_code());
        let out_bytes = stamp_index_html_asset_versions(bytes, &version_tag);
        return build_asset_response(out_bytes, content_type, "no-cache");
    }

    StatusCode::NOT_FOUND.into_response()
}

fn load_asset(
    web_dir: Option<&std::path::Path>,
    rel_path: &str,
) -> Option<(Vec<u8>, &'static str, &'static str)> {
    let clean_rel = rel_path.trim_end_matches('/');
    if clean_rel.is_empty() {
        return None;
    }

    if let Some(base_dir) = web_dir {
        let candidate = base_dir.join(clean_rel);
        if let Ok(canon) = candidate.canonicalize()
            && canon.starts_with(base_dir)
            && canon.is_file()
            && let Ok(bytes) = std::fs::read(&canon)
        {
            return Some((
                bytes,
                content_type_for(clean_rel),
                cache_control_for(clean_rel, true),
            ));
        }
    }

    WebAssets::get(clean_rel).map(|file| {
        (
            file.data.into_owned(),
            content_type_for(clean_rel),
            cache_control_for(clean_rel, cfg!(debug_assertions)),
        )
    })
}

fn build_asset_response(
    bytes: Vec<u8>,
    content_type: &'static str,
    cache_control: &'static str,
) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static(cache_control),
            ),
        ],
        bytes,
    )
        .into_response()
}

fn content_type_for(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".wasm") {
        "application/wasm"
    } else if lower.ends_with(".js") || lower.ends_with(".mjs") {
        "text/javascript; charset=utf-8"
    } else if lower.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if lower.ends_with(".html") || lower.ends_with(".htm") {
        "text/html; charset=utf-8"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".json") {
        "application/json"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".ico") {
        "image/x-icon"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".woff2") {
        "font/woff2"
    } else {
        mime_guess::from_path(path)
            .first_raw()
            .unwrap_or("application/octet-stream")
    }
}

fn stamp_index_html_asset_versions(bytes: Vec<u8>, version_tag: &str) -> Vec<u8> {
    let Ok(html) = String::from_utf8(bytes) else {
        return Vec::new();
    };
    let stamped = html
        .replace(
            "href=\"/style.css\"",
            &format!("href=\"/style.css?v={version_tag}\""),
        )
        .replace(
            "from \"/pkg/client_web.js\"",
            &format!("from \"/pkg/client_web.js?v={version_tag}\""),
        )
        .replace(
            "init().then(",
            &format!(
                "init({{ module_or_path: \"/pkg/client_web_bg.wasm?v={version_tag}\" }}).then("
            ),
        );
    stamped.into_bytes()
}

fn cache_control_for(path: &str, dev_no_cache: bool) -> &'static str {
    if path == "index.html" || path.ends_with(".html") {
        "no-cache"
    } else if dev_no_cache {
        "no-store"
    } else {
        "no-cache"
    }
}

fn is_unsafe_relative_path(path: &str) -> bool {
    std::path::Path::new(path).components().any(|comp| {
        matches!(
            comp,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    })
}

fn is_local_lan_origin(origin: &str) -> bool {
    let without_scheme = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
        .unwrap_or("");
    let host_port = without_scheme.split('/').next().unwrap_or("");
    let host = if let Some(bracketed) = host_port.strip_prefix('[') {
        bracketed.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };

    if host.eq_ignore_ascii_case("localhost") || host.to_ascii_lowercase().ends_with(".local") {
        return true;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
            IpAddr::V6(v6) => v6.is_loopback(),
        };
    }
    false
}
