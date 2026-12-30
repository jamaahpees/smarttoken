use std::io::{self, BufRead, Write};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use smarttoken_core::{RecallHit, RecallQuery, RouteDraft, Store};

const SUGGEST_MAX: usize = 3;
const SUGGEST_SIG_CHARS: usize = 120;

fn tool_defs() -> Value {
    json!([
        {
            "name": "recall_route",
            "description": "Recall verified coding routes relevant to a task before coding. Returns ranked routes packed within a token budget.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string"},
                    "persona": {"type": "string"},
                    "scope": {"type": "string"},
                    "budget_tokens": {"type": "integer"},
                    "limit": {"type": "integer"}
                },
                "required": ["query"]
            }
        },
        {
            "name": "suggest_routes",
            "description": "Return up to 3 compact metadata-only route suggestions (id, problem_sig, status, tokens_estimated). Call recall_route for full body after selecting one.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string"},
                    "persona": {"type": "string"},
                    "max": {"type": "integer", "minimum": 1, "maximum": 3}
                },
                "required": ["query"]
            }
        },
        {
            "name": "get_route",
            "description": "Get full detail of one route by id, including events and outcomes.",
            "inputSchema": {"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}
        },
        {
            "name": "list_routes",
            "description": "List routes, optionally filtered by status (draft, testing, verified, stale, archived).",
            "inputSchema": {"type": "object", "properties": {"status": {"type": "string"}}}
        },
        {
            "name": "save_route",
            "description": "Save a new route draft. Evidence is required before it can ever be verified.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "problem_sig": {"type": "string"},
                    "task_type": {"type": "string"},
                    "stack": {"type": "array", "items": {"type": "string"}},
                    "persona": {"type": "array", "items": {"type": "string"}},
                    "tool_version": {"type": "string"},
                    "verify_cmd": {"type": "string"},
                    "body": {"type": "string"}
                },
                "required": ["problem_sig"]
            }
        },
        {
            "name": "report_outcome",
            "description": "Record the outcome of using a route. kind=verify requires non-empty evidence; kind=fail records failure.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "kind": {"type": "string", "enum": ["verify", "fail", "testing", "stale", "archive", "pin"]},
                    "evidence": {"type": "string"},
                    "persona": {"type": "string"}
                },
                "required": ["id", "kind"]
            }
        },
        {
            "name": "compact_estimate",
            "description": "Deterministic compaction estimate: duplicate clusters and stale drafts. No LLM calls.",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "compact_apply",
            "description": "Apply deterministic compaction: merge verified clusters into knowledge paths and archive stale drafts.",
            "inputSchema": {"type": "object", "properties": {}}
        }
    ])
}

fn str_arg(a: &Value, k: &str) -> Option<String> {
    a.get(k).and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn arr_arg(a: &Value, k: &str) -> Vec<String> {
    a.get(k)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// Re-verify every suggestion against the store and emit bounded metadata only.
/// Missing or archived rows are silently dropped rather than trusted from the
/// in-memory hit list.
fn suggest_payload(store: &Store, hits: &[RecallHit], max: usize) -> Result<Value, String> {
    let max = max.clamp(1, SUGGEST_MAX);
    let mut suggestions = vec![];
    for h in hits {
        if suggestions.len() >= max {
            break;
        }
        let current = match store.get_route(&h.route.id).map_err(|e| e.to_string())? {
            Some(r) if r.status != "archived" => r,
            _ => continue,
        };
        suggestions.push(json!({
            "id": current.id,
            "problem_sig": truncate_chars(&current.problem_sig, SUGGEST_SIG_CHARS),
            "status": current.status,
            "tokens_estimated": h.tokens,
        }));
    }
    Ok(json!({ "suggestions": suggestions }))
}

fn call_tool(store: &Store, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "suggest_routes" => {
            let query = str_arg(args, "query").unwrap_or_default();
            if query.trim().is_empty() {
                return Err("query required".into());
            }
            if store.is_paused().map_err(|e| e.to_string())? {
                return Ok(json!({ "suggestions": [] }));
            }
            let max = args
                .get("max")
                .and_then(|v| v.as_u64())
                .map(|v| v as usize)
                .unwrap_or(SUGGEST_MAX)
                .clamp(1, SUGGEST_MAX);
            let res = store
                .recall(&RecallQuery {
                    query,
                    persona: str_arg(args, "persona"),
                    scope: None,
                    budget_tokens: Some(16000),
                    limit: Some(max),
                })
                .map_err(|e| e.to_string())?;
            suggest_payload(store, &res.hits, max)
        }
        "recall_route" => {
            let q = RecallQuery {
                query: str_arg(args, "query").unwrap_or_default(),
                persona: str_arg(args, "persona"),
                scope: str_arg(args, "scope"),
                budget_tokens: args
                    .get("budget_tokens")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as usize),
                limit: args
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as usize),
            };
            if store.is_paused().map_err(|e| e.to_string())? {
                let res = smarttoken_core::RecallResult {
                    query: q.query,
                    budget_tokens: q.budget_tokens.unwrap_or(16000).max(200),
                    tokens_used: 0,
                    hits: vec![],
                };
                return serde_json::to_value(res).map_err(|e| e.to_string());
            }
            let res = store.recall(&q).map_err(|e| e.to_string())?;
            Ok(serde_json::to_value(res).map_err(|e| e.to_string())?)
        }
        "get_route" => {
            let id = str_arg(args, "id").ok_or("id required")?;
            let route = store
                .get_route(&id)
                .map_err(|e| e.to_string())?
                .ok_or("route not found")?;
            let events = store.events_for(&id).map_err(|e| e.to_string())?;
            Ok(json!({ "route": route, "events": events }))
        }
        "list_routes" => {
            let status = str_arg(args, "status");
            let mut routes = store.list_routes().map_err(|e| e.to_string())?;
            if let Some(s) = status {
                if !s.is_empty() && s != "all" {
                    routes.retain(|r| r.status == s);
                }
            }
            Ok(json!({ "routes": routes }))
        }
        "save_route" => {
            let draft = RouteDraft {
                problem_sig: str_arg(args, "problem_sig").unwrap_or_default(),
                task_type: str_arg(args, "task_type").unwrap_or_default(),
                stack: arr_arg(args, "stack"),
                tool_version: str_arg(args, "tool_version").unwrap_or_default(),
                persona: arr_arg(args, "persona"),
                scope: str_arg(args, "scope").unwrap_or_default(),
                source: str_arg(args, "source").unwrap_or_else(|| "mcp".into()),
                verify_cmd: str_arg(args, "verify_cmd").unwrap_or_default(),
                body: str_arg(args, "body").unwrap_or_default(),
            };
            let route = store.add_route(draft).map_err(|e| e.to_string())?;
            Ok(json!({ "route": route }))
        }
        "report_outcome" => {
            let id = str_arg(args, "id").ok_or("id required")?;
            let kind = str_arg(args, "kind").ok_or("kind required")?;
            let evidence = str_arg(args, "evidence").unwrap_or_default();
            let persona = str_arg(args, "persona");
            let ev = store
                .record_event(&id, &kind, persona.as_deref(), &evidence)
                .map_err(|e| e.to_string())?;
            let route = store.get_route(&id).map_err(|e| e.to_string())?;
            Ok(json!({ "event": ev, "route": route }))
        }
        "compact_estimate" => {
            let est = store.compact_estimate().map_err(|e| e.to_string())?;
            Ok(serde_json::to_value(est).map_err(|e| e.to_string())?)
        }
        "compact_apply" => {
            let res = store.compact_apply().map_err(|e| e.to_string())?;
            Ok(serde_json::to_value(res).map_err(|e| e.to_string())?)
        }
        other => Err(format!("unknown tool: {other}")),
    }
}

pub fn dispatch(store: &Store, req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(json!({}));
    if method == "notifications/initialized" || id.is_none() {
        return None;
    }
    let id = id.unwrap();
    let resp = match method {
        "initialize" => json!({
            "jsonrpc": "2.0", "id": id,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "smarttoken", "version": env!("CARGO_PKG_VERSION") }
            }
        }),
        "tools/list" => json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": tool_defs() } }),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match call_tool(store, name, &args) {
                Ok(v) => json!({
                    "jsonrpc": "2.0", "id": id,
                    "result": { "content": [{ "type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default() }] }
                }),
                Err(e) => json!({
                    "jsonrpc": "2.0", "id": id,
                    "result": { "isError": true, "content": [{ "type": "text", "text": e }] }
                }),
            }
        }
        "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
        _ => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("method not found: {method}") } })
        }
    };
    Some(resp)
}

pub fn run_mcp(store: Arc<Mutex<Store>>) -> io::Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let line = line.trim().to_string();
        if line.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let store = match store.lock() {
            Ok(s) => s,
            Err(e) => {
                let resp = json!({"jsonrpc":"2.0","id":req.get("id").cloned().unwrap_or(json!(null)),"result":{"isError":true,"content":[{"type":"text","text":format!("store lock error: {e}")}]}});
                let _ = writeln!(stdout, "{}", resp);
                let _ = stdout.flush();
                continue;
            }
        };
        if let Some(resp) = dispatch(&store, &req) {
            let _ = writeln!(stdout, "{}", resp);
            let _ = stdout.flush();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use smarttoken_core::{RecallQuery, Route, RouteDraft};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_root(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("smarttoken-mcp-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn draft(sig: &str) -> RouteDraft {
        RouteDraft {
            problem_sig: sig.into(),
            task_type: "bugfix".into(),
            stack: vec!["node".into()],
            tool_version: String::new(),
            persona: vec!["coder".into()],
            scope: "project".into(),
            source: "test".into(),
            verify_cmd: "cargo test".into(),
            body: format!("troubleshoot {sig} with logs"),
        }
    }

    #[test]
    fn suggest_routes_returns_bounded_metadata() {
        let root = tmp_root("suggest");
        let store = Store::open(&root).unwrap();
        for i in 0..5 {
            store
                .add_route(draft(&format!("CORS preflight express failure {i}")))
                .unwrap();
        }
        let args = json!({"query": "cors preflight express", "max": 99});
        let out = call_tool(&store, "suggest_routes", &args).unwrap();
        let suggestions = out["suggestions"].as_array().unwrap();
        assert_eq!(suggestions.len(), SUGGEST_MAX);
        for s in suggestions {
            let obj = s.as_object().unwrap();
            let mut keys: Vec<&String> = obj.keys().collect();
            keys.sort();
            assert_eq!(
                keys,
                vec!["id", "problem_sig", "status", "tokens_estimated"]
            );
            assert!(s["problem_sig"].as_str().unwrap().chars().count() <= SUGGEST_SIG_CHARS);
            assert!(s["tokens_estimated"].as_u64().unwrap() > 0);
        }
        let one = call_tool(
            &store,
            "suggest_routes",
            &json!({"query": "cors", "max": 1}),
        )
        .unwrap();
        assert_eq!(one["suggestions"].as_array().unwrap().len(), 1);
        assert!(call_tool(&store, "suggest_routes", &json!({"query": " "})).is_err());
    }

    #[test]
    fn suggest_routes_reverifies_existence_in_store() {
        let root = tmp_root("suggest-verify");
        let store = Store::open(&root).unwrap();
        let real = store.add_route(draft("CORS preflight express")).unwrap();
        store
            .add_route(draft("CORS preflight express copy"))
            .unwrap();
        // Fabricate a hit whose route no longer exists in the store.
        let mut ghost = real.clone();
        ghost.id = "rt-ghost".into();
        let hit = RecallHit {
            route: ghost,
            similarity: 1.0,
            success_rate: 1.0,
            freshness: 1.0,
            score: 1.0,
            tokens: 100,
            matched: vec![],
        };
        let res = store
            .recall(&RecallQuery {
                query: "cors preflight express".into(),
                limit: Some(3),
                ..Default::default()
            })
            .unwrap();
        let mut hits = vec![hit];
        hits.extend(res.hits);
        let out = suggest_payload(&store, &hits, 3).unwrap();
        let arr = out["suggestions"].as_array().unwrap();
        assert!(arr.iter().all(|s| s["id"] != "rt-ghost"));
        assert!(!arr.is_empty());

        // Archived routes are dropped by the store re-verification too.
        store
            .record_event(&real.id, "archive", None, "retired")
            .unwrap();
        let archived = Route {
            status: "verified".into(),
            ..real.clone()
        };
        let stale_hit = RecallHit {
            route: archived,
            similarity: 1.0,
            success_rate: 1.0,
            freshness: 1.0,
            score: 1.0,
            tokens: 100,
            matched: vec![],
        };
        let out = suggest_payload(&store, &[stale_hit], 3).unwrap();
        assert!(out["suggestions"].as_array().unwrap().is_empty());
    }

    #[test]
    fn paused_store_returns_empty_mcp_retrieval() {
        let root = tmp_root("paused");
        let store = Store::open(&root).unwrap();
        store.add_route(draft("CORS preflight express")).unwrap();
        store.set_paused(true).unwrap();
        let suggested = call_tool(
            &store,
            "suggest_routes",
            &json!({"query": "cors preflight", "max": 3}),
        )
        .unwrap();
        assert!(suggested["suggestions"].as_array().unwrap().is_empty());
        let recalled = call_tool(
            &store,
            "recall_route",
            &json!({"query": "cors preflight", "budget_tokens": 1000}),
        )
        .unwrap();
        assert!(recalled["hits"].as_array().unwrap().is_empty());
        assert_eq!(recalled["tokens_used"], 0);
        store.set_paused(false).unwrap();
        let resumed = call_tool(
            &store,
            "suggest_routes",
            &json!({"query": "cors preflight", "max": 3}),
        )
        .unwrap();
        assert!(!resumed["suggestions"].as_array().unwrap().is_empty());
    }

    #[test]
    fn tool_defs_lists_suggest_routes() {
        let defs = tool_defs();
        assert!(defs
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["name"] == "suggest_routes"));
    }
}
