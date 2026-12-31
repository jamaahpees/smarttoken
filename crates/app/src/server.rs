use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use axum::extract::{Path as AxPath, Query, Request, State};
use axum::http::{header, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use smarttoken_core::recall::{score_route, similarity, tokenize};
use smarttoken_core::{Graph, GraphEdge, GraphNode, RecallQuery, RouteDraft, Store};

pub type AppState = Arc<Mutex<Store>>;

struct ServerRuntime {
    started_at: String,
    started: Instant,
}

fn server_runtime() -> &'static ServerRuntime {
    static RUNTIME: OnceLock<ServerRuntime> = OnceLock::new();
    RUNTIME.get_or_init(|| ServerRuntime {
        started_at: chrono::Utc::now().to_rfc3339(),
        started: Instant::now(),
    })
}

pub struct ApiError(pub StatusCode, pub String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<smarttoken_core::StoreError> for ApiError {
    fn from(e: smarttoken_core::StoreError) -> Self {
        let code = match &e {
            smarttoken_core::StoreError::Validation(_) => StatusCode::BAD_REQUEST,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        ApiError(code, e.to_string())
    }
}

fn internal<E: std::fmt::Display>(e: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

pub fn router(state: AppState) -> Router {
    let _ = server_runtime();
    let api = Router::new()
        .route("/status", get(status))
        .route("/routes", get(list_routes).post(create_route))
        .route("/routes/{id}", get(get_route).put(update_route))
        .route("/routes/{id}/events", post(add_event))
        .route("/recall", post(recall))
        .route("/compact/estimate", get(compact_estimate))
        .route("/compact/apply", post(compact_apply))
        .route("/paths", get(list_paths))
        .route("/graph", get(graph))
        .route("/impact", get(impact))
        .route("/runtime/pause", post(runtime_pause))
        .route("/runtime/resume", post(runtime_resume))
        .route("/runtime/stop", post(runtime_stop))
        .route("/runtime/quit", post(runtime_quit))
        .route("/runtime/autostart", post(runtime_autostart))
        .with_state(state.clone());
    Router::new()
        .nest("/api/v1", api)
        .route("/mcp", post(mcp_http))
        .layer(middleware::from_fn(auth_middleware))
        .layer(middleware::from_fn(cors_middleware))
        .fallback(static_handler)
        .with_state(state)
}

fn origin_allowed(origin: &str) -> bool {
    origin == "tauri://localhost"
        || origin.starts_with("http://tauri.localhost")
        || origin.starts_with("https://tauri.localhost")
        || origin.starts_with("http://localhost:")
        || origin.starts_with("http://127.0.0.1:")
}

fn apply_cors_headers(resp: &mut Response, origin: &str) {
    let headers = resp.headers_mut();
    if let Ok(value) = header::HeaderValue::from_str(origin) {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, value);
    }
    headers.insert(header::VARY, header::HeaderValue::from_static("Origin"));
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        header::HeaderValue::from_static("GET, POST, PUT, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        header::HeaderValue::from_static("Authorization, Content-Type"),
    );
}

async fn cors_middleware(req: Request, next: Next) -> Response {
    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let allowed = origin_allowed(&origin);
    if req.method() == Method::OPTIONS {
        let mut resp = StatusCode::NO_CONTENT.into_response();
        if allowed {
            apply_cors_headers(&mut resp, &origin);
        }
        return resp;
    }
    let mut resp = next.run(req).await;
    if allowed {
        apply_cors_headers(&mut resp, &origin);
    }
    resp
}

async fn auth_middleware(req: Request, next: Next) -> Response {
    let token = std::env::var("SMARTTOKEN_TOKEN").unwrap_or_default();
    let path = req.uri().path().to_string();
    let protected = path.starts_with("/api/") || path == "/mcp";
    if !token.is_empty() && protected {
        let ok = req
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .map(|v| v == format!("Bearer {token}"))
            .unwrap_or(false);
        if !ok {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "unauthorized" })),
            )
                .into_response();
        }
    }
    next.run(req).await
}

async fn mcp_http(State(st): State<AppState>, Json(req): Json<Value>) -> Response {
    let store = match st.lock() {
        Ok(s) => s,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response()
        }
    };
    match crate::mcp::dispatch(&store, &req) {
        Some(v) => Json(v).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

async fn status(State(st): State<AppState>) -> Result<Json<Value>, ApiError> {
    let store = st.lock().map_err(internal)?;
    let routes = store.list_routes()?;
    let paths = store.list_paths()?;
    let paused = store.is_paused()?;
    let root = store.root.clone();
    let mut counts = serde_json::Map::new();
    for s in ["draft", "testing", "verified", "stale", "archived"] {
        counts.insert(
            s.into(),
            json!(routes.iter().filter(|r| r.status == s).count()),
        );
    }
    let runtime = server_runtime();
    let autostart = crate::startup::status(&root, crate::startup::AUTOSTART_PORT);
    Ok(Json(json!({
        "name": "SmartToken",
        "version": env!("CARGO_PKG_VERSION"),
        "root": store.root.to_string_lossy(),
        "routes": routes.len(),
        "paths": paths.len(),
        "counts": counts,
        "paused": paused,
        "autostart": autostart,
        "runtime": {
            "server": "running",
            "pid": std::process::id(),
            "started_at": runtime.started_at,
            "uptime_seconds": runtime.started.elapsed().as_secs(),
            "transport": ["http", "mcp-http", "gui"],
        },
    })))
}

async fn runtime_pause(State(st): State<AppState>) -> Result<Json<Value>, ApiError> {
    let store = st.lock().map_err(internal)?;
    store.set_paused(true)?;
    Ok(Json(json!({ "ok": true, "paused": true })))
}

async fn runtime_resume(State(st): State<AppState>) -> Result<Json<Value>, ApiError> {
    let store = st.lock().map_err(internal)?;
    store.set_paused(false)?;
    Ok(Json(json!({ "ok": true, "paused": false })))
}

fn shutdown_notify() -> &'static tokio::sync::Notify {
    static NOTIFY: OnceLock<tokio::sync::Notify> = OnceLock::new();
    NOTIFY.get_or_init(tokio::sync::Notify::new)
}

fn schedule_shutdown() {
    let notify = shutdown_notify();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        notify.notify_one();
    });
}

/// Await this in `axum::serve(...).with_graceful_shutdown(...)`.
pub async fn shutdown_signal() {
    shutdown_notify().notified().await;
}

async fn runtime_stop() -> Json<Value> {
    schedule_shutdown();
    Json(json!({ "ok": true, "action": "stop" }))
}

async fn runtime_quit() -> Json<Value> {
    schedule_shutdown();
    Json(json!({ "ok": true, "action": "quit" }))
}

#[derive(Deserialize)]
struct AutostartRequest {
    enabled: bool,
}

async fn runtime_autostart(
    State(st): State<AppState>,
    Json(body): Json<AutostartRequest>,
) -> Result<Json<Value>, ApiError> {
    let root = {
        let store = st.lock().map_err(internal)?;
        store.root.clone()
    };
    let status = crate::startup::set_enabled(body.enabled, &root, crate::startup::AUTOSTART_PORT)
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::to_value(status).map_err(internal)?))
}

#[derive(Deserialize)]
struct RouteFilter {
    status: Option<String>,
    persona: Option<String>,
    q: Option<String>,
}

async fn list_routes(
    State(st): State<AppState>,
    Query(f): Query<RouteFilter>,
) -> Result<Json<Value>, ApiError> {
    let store = st.lock().map_err(internal)?;
    let mut routes = store.list_routes()?;
    if let Some(s) = &f.status {
        if !s.is_empty() && s != "all" {
            routes.retain(|r| r.status == *s);
        }
    }
    if let Some(p) = &f.persona {
        if !p.is_empty() {
            routes.retain(|r| r.persona.iter().any(|x| x == p) || r.persona.is_empty());
        }
    }
    if let Some(q) = &f.q {
        let q = q.to_lowercase();
        if !q.is_empty() {
            routes.retain(|r| {
                r.problem_sig.to_lowercase().contains(&q)
                    || r.body.to_lowercase().contains(&q)
                    || r.stack.join(" ").to_lowercase().contains(&q)
            });
        }
    }
    Ok(Json(json!({ "routes": routes })))
}

async fn create_route(
    State(st): State<AppState>,
    Json(draft): Json<RouteDraft>,
) -> Result<Json<Value>, ApiError> {
    let store = st.lock().map_err(internal)?;
    let route = store.add_route(draft)?;
    Ok(Json(json!({ "route": route })))
}

async fn get_route(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
) -> Result<Json<Value>, ApiError> {
    let store = st.lock().map_err(internal)?;
    let route = store
        .get_route(&id)?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, format!("route not found: {id}")))?;
    let events = store.events_for(&id)?;
    let (ok, fail) = store.outcome_counts(&id)?;
    Ok(Json(
        json!({ "route": route, "events": events, "outcomes": { "ok": ok, "fail": fail } }),
    ))
}

#[derive(Deserialize)]
struct UpdateRoute {
    problem_sig: Option<String>,
    task_type: Option<String>,
    stack: Option<Vec<String>>,
    tool_version: Option<String>,
    persona: Option<Vec<String>>,
    scope: Option<String>,
    verify_cmd: Option<String>,
    body: Option<String>,
    pinned: Option<bool>,
}

async fn update_route(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(u): Json<UpdateRoute>,
) -> Result<Json<Value>, ApiError> {
    let store = st.lock().map_err(internal)?;
    let mut r = store
        .get_route(&id)?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, format!("route not found: {id}")))?;
    if let Some(v) = u.problem_sig {
        r.problem_sig = v;
    }
    if let Some(v) = u.task_type {
        r.task_type = v;
    }
    if let Some(v) = u.stack {
        r.stack = v;
    }
    if let Some(v) = u.tool_version {
        r.tool_version = v;
    }
    if let Some(v) = u.persona {
        r.persona = v;
    }
    if let Some(v) = u.scope {
        r.scope = v;
    }
    if let Some(v) = u.verify_cmd {
        r.verify_cmd = v;
    }
    if let Some(v) = u.body {
        r.body = v;
    }
    if let Some(v) = u.pinned {
        r.pinned = v;
    }
    r.updated_at = Store::now_string();
    let saved = store.save_route(&r)?;
    Ok(Json(json!({ "route": saved })))
}

#[derive(Deserialize)]
struct EventBody {
    kind: String,
    #[serde(default)]
    persona: Option<String>,
    #[serde(default)]
    evidence: String,
}

async fn add_event(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(b): Json<EventBody>,
) -> Result<Json<Value>, ApiError> {
    let store = st.lock().map_err(internal)?;
    let ev = store.record_event(&id, &b.kind, b.persona.as_deref(), &b.evidence)?;
    let route = store.get_route(&id)?;
    Ok(Json(json!({ "event": ev, "route": route })))
}

async fn recall(
    State(st): State<AppState>,
    Json(q): Json<RecallQuery>,
) -> Result<Json<Value>, ApiError> {
    let store = st.lock().map_err(internal)?;
    let res = store.recall(&q)?;
    Ok(Json(serde_json::to_value(res).map_err(internal)?))
}

async fn impact(State(st): State<AppState>) -> Result<Json<Value>, ApiError> {
    let store = st.lock().map_err(internal)?;
    Ok(Json(
        serde_json::to_value(store.impact()?).map_err(internal)?,
    ))
}

async fn compact_estimate(State(st): State<AppState>) -> Result<Json<Value>, ApiError> {
    let store = st.lock().map_err(internal)?;
    Ok(Json(
        serde_json::to_value(store.compact_estimate()?).map_err(internal)?,
    ))
}

async fn compact_apply(State(st): State<AppState>) -> Result<Json<Value>, ApiError> {
    let store = st.lock().map_err(internal)?;
    Ok(Json(
        serde_json::to_value(store.compact_apply()?).map_err(internal)?,
    ))
}

async fn list_paths(State(st): State<AppState>) -> Result<Json<Value>, ApiError> {
    let store = st.lock().map_err(internal)?;
    Ok(Json(json!({ "paths": store.list_paths()? })))
}

async fn graph(State(st): State<AppState>) -> Result<Json<Value>, ApiError> {
    let store = st.lock().map_err(internal)?;
    let routes = store.list_routes()?;
    let paths = store.list_paths()?;
    let mut nodes = vec![];
    let mut edges = vec![];
    for r in &routes {
        let (ok, fail) = store.outcome_counts(&r.id)?;
        let (score, _, _) = score_route(&store, r, 1.0)?;
        nodes.push(GraphNode {
            id: r.id.clone(),
            label: r.problem_sig.clone(),
            kind: "route".into(),
            status: r.status.clone(),
            score,
            uses: ok + fail,
            pinned: r.pinned,
            ts: r.updated_at.clone(),
        });
        if let Some(m) = &r.merged_into {
            edges.push(GraphEdge {
                source: r.id.clone(),
                target: m.clone(),
                kind: "merged_into".into(),
                weight: 1.0,
            });
        }
    }
    for p in &paths {
        nodes.push(GraphNode {
            id: p.id.clone(),
            label: p.title.clone(),
            kind: "path".into(),
            status: "path".into(),
            score: 1.0,
            uses: p.route_ids.len() as u32,
            pinned: false,
            ts: p.created_at.clone(),
        });
        for rid in &p.route_ids {
            edges.push(GraphEdge {
                source: p.id.clone(),
                target: rid.clone(),
                kind: "derived_from".into(),
                weight: 1.0,
            });
        }
    }
    let active: Vec<_> = routes.iter().filter(|r| r.status != "archived").collect();
    for (i, item) in active.iter().enumerate() {
        let mut sims: Vec<(usize, f64)> = vec![];
        let qi = tokenize(&format!("{} {}", item.problem_sig, item.task_type));
        for (j, other) in active.iter().enumerate() {
            if i == j {
                continue;
            }
            let (s, _) = similarity(&qi, other);
            if s >= 0.22 {
                sims.push((j, s));
            }
        }
        sims.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        for (j, s) in sims.into_iter().take(3) {
            if i < j {
                edges.push(GraphEdge {
                    source: active[i].id.clone(),
                    target: active[j].id.clone(),
                    kind: "similar_to".into(),
                    weight: s,
                });
            }
        }
    }
    let g = Graph { nodes, edges };
    Ok(Json(serde_json::to_value(g).map_err(internal)?))
}

fn safe_rel_path(rel: &str) -> bool {
    if rel.contains('\\') || rel.contains('\0') || rel.starts_with('/') {
        return false;
    }
    !rel.split('/').any(|seg| seg == ".." || seg == ".")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{safe_rel_path, static_content_type};

    #[test]
    fn static_path_rejects_traversal() {
        assert!(safe_rel_path("assets/app.js"));
        assert!(safe_rel_path("index.html"));
        assert!(safe_rel_path(""));
        assert!(!safe_rel_path("../secret.txt"));
        assert!(!safe_rel_path("assets/../../secret.txt"));
        assert!(!safe_rel_path("..\\secret.txt"));
        assert!(!safe_rel_path("/etc/passwd"));
    }

    #[test]
    fn static_content_type_covers_brand_images() {
        assert_eq!(
            static_content_type(Path::new("index.html")),
            "text/html; charset=utf-8"
        );
        assert_eq!(
            static_content_type(Path::new("app.js")),
            "application/javascript; charset=utf-8"
        );
        assert_eq!(
            static_content_type(Path::new("app.css")),
            "text/css; charset=utf-8"
        );
        assert_eq!(static_content_type(Path::new("logo.png")), "image/png");
        assert_eq!(static_content_type(Path::new("backdrop.jpg")), "image/jpeg");
        assert_eq!(
            static_content_type(Path::new("backdrop.webp")),
            "image/webp"
        );
        assert_eq!(
            static_content_type(Path::new("favicon.ico")),
            "image/x-icon"
        );
        assert_eq!(
            static_content_type(Path::new("unknown.bin")),
            "application/octet-stream"
        );
    }
}

fn static_content_type(file: &Path) -> &'static str {
    match file.extension().and_then(|s| s.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        _ => "application/octet-stream",
    }
}

#[allow(clippy::items_after_test_module)]
async fn static_handler(State(st): State<AppState>, uri: Uri) -> Response {
    let path = uri.path();
    if path.starts_with("/api/") {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "not found" }))).into_response();
    }
    let dist: PathBuf = {
        let store = match st.lock() {
            Ok(s) => s,
            Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "state error").into_response(),
        };
        store.root.join("web").join("dist")
    };
    let rel = path.trim_start_matches('/');
    if !safe_rel_path(rel) {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    let candidate = if rel.is_empty() {
        dist.join("index.html")
    } else {
        dist.join(rel)
    };
    let file = if candidate.is_file() {
        candidate
    } else {
        dist.join("index.html")
    };
    match tokio::fs::read(&file).await {
        Ok(bytes) => {
            let ct = static_content_type(&file);
            let mut resp = ([(header::CONTENT_TYPE, ct)], bytes).into_response();
            if ct.starts_with("text/html") {
                resp.headers_mut().insert(
                    header::CONTENT_SECURITY_POLICY,
                    header::HeaderValue::from_static(
                        "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'",
                    ),
                );
            }
            resp
        }
        Err(_) => (
            StatusCode::NOT_FOUND,
            "GUI belum dibuild. Jalankan: cd web && npm install && npm run build",
        )
            .into_response(),
    }
}
