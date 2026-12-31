use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::to_bytes;
use axum::extract::{Request, State};
use axum::http::{header, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Router;
use smarttoken_core::{RecallQuery, Store};

type ForwardResult = Result<(u16, Vec<(String, String)>, Vec<u8>), String>;

#[derive(Clone)]
pub struct ProxyState {
    pub store: Arc<Mutex<Store>>,
    pub upstream: String,
    pub timeout_ms: u64,
}

async fn handle(State(st): State<ProxyState>, req: Request) -> Response {
    let method = req.method().clone();
    let path = req
        .uri()
        .path_and_query()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| "/".into());
    let headers = req.headers().clone();
    let body = to_bytes(req.into_body(), 16 * 1024 * 1024)
        .await
        .unwrap_or_default();

    let query = headers
        .get("x-smarttoken-query")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| path.clone());
    let budget: usize = headers
        .get("x-smarttoken-budget")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse().ok())
        .unwrap_or(4000);

    // Pre-request recall: in-process, bounded, fail-open.
    let store = st.store.clone();
    let recall_fut = tokio::task::spawn_blocking(move || {
        let s = store.lock().ok()?;
        if s.is_paused().ok()? {
            return None;
        }
        let res = s
            .recall(&RecallQuery {
                query,
                budget_tokens: Some(budget),
                limit: Some(8),
                ..Default::default()
            })
            .ok()?;
        Some(res)
    });
    let routes = match tokio::time::timeout(Duration::from_millis(st.timeout_ms), recall_fut).await
    {
        Ok(Ok(Some(res))) => res
            .hits
            .iter()
            .map(|h| h.route.id.clone())
            .collect::<Vec<_>>()
            .join(","),
        _ => String::new(),
    };

    let upstream = st.upstream.clone();
    let method_s = method.to_string();
    let headers_vec: Vec<(String, String)> = headers
        .iter()
        .filter_map(|(k, v)| {
            let name = k.as_str().to_lowercase();
            if matches!(
                name.as_str(),
                "host" | "content-length" | "connection" | "transfer-encoding"
            ) {
                return None;
            }
            v.to_str().ok().map(|s| (name, s.to_string()))
        })
        .collect();
    let body_vec = body.to_vec();
    let forwarded = tokio::task::spawn_blocking(move || -> ForwardResult {
        let url = format!("{}{}", upstream.trim_end_matches('/'), path);
        let mut r = ureq::request(&method_s, &url);
        for (k, v) in &headers_vec {
            r = r.set(k, v);
        }
        let collect = |resp: ureq::Response| -> (u16, Vec<(String, String)>, Vec<u8>) {
            let status = resp.status();
            let hs = resp
                .headers_names()
                .into_iter()
                .filter_map(|n| resp.header(&n).map(|v| (n, v.to_string())))
                .collect();
            let mut buf = vec![];
            let _ = resp.into_reader().read_to_end(&mut buf);
            (status, hs, buf)
        };
        match r.send_bytes(&body_vec) {
            Ok(resp) => Ok(collect(resp)),
            Err(ureq::Error::Status(_, resp)) => Ok(collect(resp)),
            Err(e) => Err(e.to_string()),
        }
    })
    .await;

    match forwarded {
        Ok(Ok((status, hs, buf))) => {
            let mut resp = Response::builder()
                .status(StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY));
            for (k, v) in hs {
                if k.eq_ignore_ascii_case("transfer-encoding")
                    || k.eq_ignore_ascii_case("content-length")
                    || k.eq_ignore_ascii_case("connection")
                {
                    continue;
                }
                resp = resp.header(k, v);
            }
            if let Ok(hv) = HeaderValue::from_str(&routes) {
                resp = resp.header("x-smarttoken-routes", hv);
            }
            resp.body(axum::body::Body::from(buf))
                .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
        }
        _ => (
            StatusCode::BAD_GATEWAY,
            [(
                HeaderName::from_static("x-smarttoken-routes"),
                HeaderValue::from_str(&routes).unwrap_or(HeaderValue::from_static("")),
            )],
            "upstream unavailable",
        )
            .into_response(),
    }
}

pub async fn run_proxy(
    store: Arc<Mutex<Store>>,
    port: u16,
    upstream: String,
    timeout_ms: u64,
) -> Result<(), Box<dyn std::error::Error>> {
    let state = ProxyState {
        store,
        upstream: upstream.clone(),
        timeout_ms,
    };
    let app = Router::new().fallback(handle).with_state(state);
    let addr = format!("127.0.0.1:{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("SmartToken pre-routing proxy on http://{addr} -> {upstream} (recall budget {timeout_ms}ms, fail-open)");
    axum::serve(listener, app).await?;
    Ok(())
}

#[allow(dead_code)]
fn _ensure_header_import(_: header::HeaderName) {}
