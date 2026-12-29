use std::io::{self, BufRead, Write};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use smarttoken_core::{RecallQuery, RouteDraft, Store};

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

fn call_tool(store: &Store, name: &str, args: &Value) -> Result<Value, String> {
    match name {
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
        let id = req.get("id").cloned();
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or(json!({}));
        if method == "notifications/initialized" || id.is_none() {
            continue;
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
            "tools/list" => {
                json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": tool_defs() } })
            }
            "tools/call" => {
                let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let store = match store.lock() {
                    Ok(s) => s,
                    Err(e) => {
                        let resp = json!({"jsonrpc":"2.0","id":id,"result":{"isError":true,"content":[{"type":"text","text":format!("store lock error: {e}")}]}});
                        let _ = writeln!(stdout, "{}", resp);
                        let _ = stdout.flush();
                        continue;
                    }
                };
                match call_tool(&store, name, &args) {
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
        let _ = writeln!(stdout, "{}", resp);
        let _ = stdout.flush();
    }
    Ok(())
}
