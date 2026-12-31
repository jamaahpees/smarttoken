mod acs;
mod eval;
mod llm;
mod mcp;
mod proxy;
mod seed;
mod server;
mod startup;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use smarttoken_core::{RecallQuery, RouteDraft, Store};

const AGENTS_BLOCK: &str = "\n<!-- smarttoken:start -->\n## SmartToken route memory\n\n- Before coding, call MCP tool `recall_route` with the task (and active persona) to reuse verified routes.\n- After verification succeeds, call `report_outcome` with `kind: \"verify\"` and real evidence (command, exit code, output excerpt, commit).\n- Never promote a route to verified without evidence. Details: `.smarttoken/rules/`.\n<!-- smarttoken:end -->\n";

const DEFAULT_RULES: &[(&str, &str)] = &[
    (
        "rules/routing-memory.md",
        "# Routing memory rules\n\n- Route status lifecycle: draft -> testing -> verified -> stale -> archived.\n- `verified` requires non-empty evidence: command, exit code, output excerpt/hash, commit, tool version.\n- Agent proposes, engine validates, human decides. No hard delete; archive is reversible.\n- No secret ever stored in routes or evidence; scanner rejects before save.\n- Persona affects retrieval scope and answer format, never truth.\n",
    ),
    (
        "rules/context7.md",
        "# Context7 rules\n\n- Before writing code that uses a library API, query Context7 for current docs.\n- Save only the facts used as a route with `source: context7`, `library_id`, `library_version`.\n- If repo library version differs, mark the route stale and re-check docs.\n",
    ),
    (
        "rules/compaction.md",
        "# Compaction rules\n\n- Compaction is user-triggered only. No background LLM calls.\n- Default compaction is deterministic: cluster verified routes by task_type + stack, pick canonical by outcomes, archive others with merged_into, create knowledge path.\n- Optional LLM compaction requires high-intelligence model, dry-run, validator, approval.\n- Evidence and events are never deleted.\n",
    ),
];

const CONFIG_TOML: &str = r#"# SmartToken project config
project = "smarttoken"

[recall]
default_budget_tokens = 16000
max_budget_fraction = 0.10

[models.compactor]
# Optional. Engine never calls an LLM unless you run compact --model
provider = "openai-compatible"
model = ""
context_window = 200000
reserve_output = 16000
safety_margin = 0.10

[personas]
active = ["coder", "debugger", "reviewer"]
"#;

const ROUTE_TEMPLATE: &str = r#"---
id: rt-template
problem_sig: "Short symptom or task"
task_type: bugfix
stack: [node]
tool_version: ""
persona: [coder, debugger]
scope: project
source: manual
status: draft
verify_cmd: ""
merged_from: []
merged_into: ""
pinned: false
created_at: ""
updated_at: ""
---

## Gejala

## Langkah
1.

## Verifikasi

## Jebakan

## Bukti
"#;

fn repo_root(args: &mut Vec<String>) -> PathBuf {
    let mut root = std::env::var("SMARTTOKEN_ROOT")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    if let Some(pos) = args.iter().position(|a| a == "--root") {
        if pos + 1 < args.len() {
            root = PathBuf::from(args[pos + 1].clone());
            args.drain(pos..=pos + 1);
        }
    }
    root
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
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

// --------------------------------------------------------------- Hooks ---

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HookProfile {
    Minimal,
    Standard,
    Strict,
}

impl HookProfile {
    fn parse(value: &str) -> Option<Self> {
        match value.trim().to_lowercase().as_str() {
            "minimal" => Some(Self::Minimal),
            "standard" => Some(Self::Standard),
            "strict" => Some(Self::Strict),
            _ => None,
        }
    }

    fn from_env() -> Self {
        std::env::var("SMARTTOKEN_HOOK_PROFILE")
            .ok()
            .and_then(|v| Self::parse(&v))
            .unwrap_or(Self::Standard)
    }

    fn allows(self, hook: &str) -> bool {
        match self {
            Self::Minimal => matches!(hook, "session-start"),
            Self::Standard => matches!(hook, "session-start" | "session-end" | "pre-compact"),
            Self::Strict => matches!(
                hook,
                "session-start" | "session-end" | "pre-compact" | "user-prompt"
            ),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Minimal => "minimal",
            Self::Standard => "standard",
            Self::Strict => "strict",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HookGate {
    Run,
    SkipDisabled,
    SkipProfile,
}

fn parse_disabled_hooks(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn disabled_hooks_from_env() -> Vec<String> {
    parse_disabled_hooks(&std::env::var("SMARTTOKEN_DISABLED_HOOKS").unwrap_or_default())
}

fn hook_gate(hook: &str, profile: HookProfile, disabled: &[String]) -> HookGate {
    let hook = hook.to_lowercase();
    if disabled.iter().any(|d| d == "*" || d == &hook) {
        HookGate::SkipDisabled
    } else if !profile.allows(&hook) {
        HookGate::SkipProfile
    } else {
        HookGate::Run
    }
}

fn hook_timeout_ms() -> u64 {
    std::env::var("SMARTTOKEN_HOOK_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(2000)
        .clamp(50, 30000)
}

fn run_with_timeout<T: Send + 'static>(
    timeout_ms: u64,
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ()> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(std::time::Duration::from_millis(timeout_ms))
        .map_err(|_| ())
}

/// Planned hook action for `--dry-run`: prints intent without opening the
/// store or writing files/telemetry.
fn hook_dry_run_plan(hook: &str, rest: &[String]) -> String {
    match hook {
        "session-start" => format!(
            "dry-run: hook session-start would recall routes for task {:?} (profile {})",
            flag(rest, "--task").unwrap_or_default(),
            HookProfile::from_env().label()
        ),
        "session-end" => format!(
            "dry-run: hook session-end would save draft route {:?} (no files or DB writes)",
            flag(rest, "--sig")
                .or_else(|| flag(rest, "--file"))
                .unwrap_or_default()
        ),
        "pre-compact" => format!(
            "dry-run: hook pre-compact would emit up to 3 bounded routes for task {:?}",
            flag(rest, "--task")
                .or_else(|| flag(rest, "--query"))
                .unwrap_or_default()
        ),
        "user-prompt" => format!(
            "dry-run: hook user-prompt would emit up to 3 advisory suggestions for prompt {:?}",
            flag(rest, "--prompt")
                .or_else(|| flag(rest, "--task"))
                .unwrap_or_default()
        ),
        other => format!("dry-run: unknown hook {other}"),
    }
}

fn hook_stdin_field(value: &serde_json::Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(text) = value.get(*key).and_then(|v| v.as_str()) {
            if !text.trim().is_empty() {
                return Some(text.chars().take(2000).collect());
            }
        }
    }
    None
}

/// Merge hook payload (Claude/Antigravity/Codex hook stdin JSON) into CLI
/// args without overriding explicit flags. `--stdin` is a no-op when no
/// stdin payload was supplied.
fn augment_hook_args(
    hook: &str,
    rest: &[String],
    stdin_payload: Option<&serde_json::Value>,
) -> Vec<String> {
    let mut out = rest.to_vec();
    if out.iter().any(|a| a == "--prompt" || a == "--task") {
        return out;
    }
    let Some(value) = stdin_payload else {
        return out;
    };
    let keys: &[&str] = if hook == "user-prompt" {
        &["prompt", "task", "message", "cwd"]
    } else {
        &["task", "prompt", "cwd"]
    };
    if let Some(text) = hook_stdin_field(value, keys) {
        if hook == "user-prompt" {
            out.push("--prompt".into());
        } else {
            out.push("--task".into());
        }
        out.push(text);
    }
    out
}

fn read_hook_stdin(rest: &[String]) -> Option<serde_json::Value> {
    if !rest.iter().any(|a| a == "--stdin") {
        return None;
    }
    let mut buf = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut buf).ok()?;
    if buf.trim().is_empty() {
        return None;
    }
    serde_json::from_str(&buf).ok()
}

fn execute_hook(root: &Path, hook: &str, rest: &[String]) -> Result<String, String> {
    let store = Store::open(root).map_err(|e| e.to_string())?;
    if store.is_paused().map_err(|e| e.to_string())? {
        return Ok(String::new());
    }
    match hook {
        "session-start" => {
            let task = flag(rest, "--task").unwrap_or_default();
            let q = RecallQuery {
                query: task,
                persona: flag(rest, "--persona"),
                scope: flag(rest, "--scope"),
                budget_tokens: flag(rest, "--budget").and_then(|v| v.parse().ok()),
                limit: flag(rest, "--limit").and_then(|v| v.parse().ok()),
            };
            let res = store.recall(&q).map_err(|e| e.to_string())?;
            if rest.iter().any(|a| a == "--json") {
                serde_json::to_string_pretty(&res).map_err(|e| e.to_string())
            } else {
                let mut out = format!(
                    "# SmartToken recall ({} tokens used / {})",
                    res.tokens_used, res.budget_tokens
                );
                for h in &res.hits {
                    out.push_str(&format!(
                        "\n\n## {} [{:.2}] {}\nverify: {}\n{}",
                        h.route.problem_sig,
                        h.score,
                        h.route.id,
                        h.route.verify_cmd,
                        truncate_chars(&h.route.body, 800)
                    ));
                }
                Ok(out)
            }
        }
        "pre-compact" => {
            let task = flag(rest, "--task")
                .or_else(|| flag(rest, "--query"))
                .unwrap_or_default();
            let budget = flag(rest, "--budget")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(2000)
                .clamp(200, 8000);
            let limit = flag(rest, "--limit")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(3)
                .clamp(1, 3);
            let q = RecallQuery {
                query: task,
                persona: flag(rest, "--persona"),
                scope: flag(rest, "--scope"),
                budget_tokens: Some(budget),
                limit: Some(limit),
            };
            let res = store.recall(&q).map_err(|e| e.to_string())?;
            if res.hits.is_empty() {
                return Ok("No matching SmartToken routes to carry across compaction.".into());
            }
            let mut out = format!(
                "# SmartToken pre-compact context ({} tokens used / {})",
                res.tokens_used, res.budget_tokens
            );
            for h in &res.hits {
                out.push_str(&format!(
                    "\n\n## [{}] {} ({})\nverify: {}\n{}",
                    h.route.status,
                    h.route.problem_sig,
                    h.route.id,
                    h.route.verify_cmd,
                    truncate_chars(&h.route.body, 300)
                ));
            }
            Ok(truncate_chars(&out, 4000))
        }
        "user-prompt" => {
            let query = flag(rest, "--prompt")
                .or_else(|| flag(rest, "--task"))
                .unwrap_or_default();
            if query.trim().is_empty() {
                return Ok(String::new());
            }
            let q = RecallQuery {
                query,
                persona: flag(rest, "--persona"),
                scope: flag(rest, "--scope"),
                budget_tokens: Some(1200),
                limit: Some(3),
            };
            let res = store.recall(&q).map_err(|e| e.to_string())?;
            if res.hits.is_empty() {
                return Ok(String::new());
            }
            if rest.iter().any(|a| a == "--json") {
                let mut suggestions = vec![];
                for h in &res.hits {
                    let Some(r) = store.get_route(&h.route.id).map_err(|e| e.to_string())? else {
                        continue;
                    };
                    if r.status == "archived" {
                        continue;
                    }
                    suggestions.push(serde_json::json!({
                        "id": r.id,
                        "problem_sig": truncate_chars(&r.problem_sig, 120),
                        "status": r.status,
                        "tokens_estimated": h.tokens,
                    }));
                    if suggestions.len() >= 3 {
                        break;
                    }
                }
                return serde_json::to_string_pretty(
                    &serde_json::json!({ "suggestions": suggestions }),
                )
                .map_err(|e| e.to_string());
            }
            let enforce = rest.iter().any(|a| a == "--enforce");
            let mut lines = vec![];
            for h in res.hits.iter().take(3) {
                lines.push(format!(
                    "- [{}] {} ({})",
                    h.route.status,
                    truncate_chars(&h.route.problem_sig, 120),
                    h.route.id
                ));
            }
            if enforce {
                Ok(format!(
                    "SmartToken enforcement (ON): use `suggest_routes`/`recall_route` before coding and `report_outcome` with evidence after verification.\nSmartToken suggestions:\n{}",
                    lines.join("\n")
                ))
            } else {
                Ok(format!(
                    "SmartToken suggestions (advisory):\n{}",
                    lines.join("\n")
                ))
            }
        }
        "session-end" => {
            let payload: RouteDraft = if let Some(f) = flag(rest, "--file") {
                serde_json::from_str(&fs::read_to_string(&f).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?
            } else {
                RouteDraft {
                    problem_sig: flag(rest, "--sig").unwrap_or_default(),
                    task_type: flag(rest, "--task-type").unwrap_or_default(),
                    stack: flag(rest, "--stack")
                        .map(|s| {
                            s.split(',')
                                .map(|x| x.trim().to_string())
                                .filter(|x| !x.is_empty())
                                .collect()
                        })
                        .unwrap_or_default(),
                    tool_version: flag(rest, "--tool-version").unwrap_or_default(),
                    persona: flag(rest, "--persona")
                        .map(|s| {
                            s.split(',')
                                .map(|x| x.trim().to_string())
                                .filter(|x| !x.is_empty())
                                .collect()
                        })
                        .unwrap_or_default(),
                    scope: flag(rest, "--scope").unwrap_or_default(),
                    source: "hook".into(),
                    verify_cmd: flag(rest, "--verify").unwrap_or_default(),
                    body: flag(rest, "--body").unwrap_or_default(),
                }
            };
            let r = store.add_route(payload).map_err(|e| e.to_string())?;
            if let Some(ev) = flag(rest, "--evidence") {
                if !ev.trim().is_empty() {
                    store
                        .record_event(&r.id, "testing", None, &ev)
                        .map_err(|e| e.to_string())?;
                }
            }
            serde_json::to_string_pretty(&r).map_err(|e| e.to_string())
        }
        other => Err(format!("unknown hook: {other}")),
    }
}

// -------------------------------------------------------------- Doctor ---

#[derive(Debug, Clone, Default, serde::Serialize)]
struct DoctorDiagnostics {
    db_exists: bool,
    integrity_ok: bool,
    integrity_detail: String,
    routes: usize,
    paths: usize,
    fts_rows: usize,
    vec_rows: usize,
    missing_fts: usize,
    orphan_fts: usize,
    missing_vec: usize,
    orphan_vec: usize,
    stale_vec_model: usize,
    drift_sample: Vec<String>,
    db_size_bytes: u64,
    recall_logs: usize,
    eval_runs: usize,
    oldest_recall: Option<String>,
    prune_hint: Option<String>,
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Read-only SQLite diagnostics: integrity, routes/FTS/vector drift, DB size
/// and retention prune hints. Never writes to the database.
fn run_doctor_diagnostics(db_path: &Path) -> Result<DoctorDiagnostics, String> {
    let mut diag = DoctorDiagnostics {
        db_exists: db_path.is_file(),
        ..Default::default()
    };
    if !diag.db_exists {
        diag.integrity_detail = "missing database (run smarttoken init)".into();
        return Ok(diag);
    }
    let conn =
        rusqlite::Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(2000));

    // Integrity (bounded to 5 result rows).
    {
        let mut stmt = conn
            .prepare("PRAGMA integrity_check")
            .map_err(|e| e.to_string())?;
        let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
        let mut lines = vec![];
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let line: String = row.get(0).map_err(|e| e.to_string())?;
            lines.push(line);
            if lines.len() >= 5 {
                break;
            }
        }
        diag.integrity_ok = lines.len() == 1 && lines[0].eq_ignore_ascii_case("ok");
        diag.integrity_detail = if diag.integrity_ok {
            "ok".into()
        } else {
            truncate_chars(&lines.join("; "), 200)
        };
    }

    let collect_ids = |sql: &str| -> Result<std::collections::HashSet<String>, String> {
        let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        let mut set = std::collections::HashSet::new();
        for r in rows {
            set.insert(r.map_err(|e| e.to_string())?);
        }
        Ok(set)
    };
    let routes = collect_ids("SELECT id FROM routes")?;
    let fts = collect_ids("SELECT id FROM routes_fts")?;
    let vec = collect_ids("SELECT route_id FROM route_vec")?;
    diag.routes = routes.len();
    diag.fts_rows = fts.len();
    diag.vec_rows = vec.len();
    diag.paths = conn
        .query_row("SELECT COUNT(*) FROM paths", [], |r| r.get::<_, i64>(0))
        .unwrap_or(0)
        .max(0) as usize;

    let mut missing_fts: Vec<String> = routes.difference(&fts).cloned().collect();
    let mut orphan_fts: Vec<String> = fts.difference(&routes).cloned().collect();
    let mut missing_vec: Vec<String> = routes.difference(&vec).cloned().collect();
    let mut orphan_vec: Vec<String> = vec.difference(&routes).cloned().collect();
    missing_fts.sort();
    orphan_fts.sort();
    missing_vec.sort();
    orphan_vec.sort();
    diag.missing_fts = missing_fts.len();
    diag.orphan_fts = orphan_fts.len();
    diag.missing_vec = missing_vec.len();
    diag.orphan_vec = orphan_vec.len();
    let mut sample = vec![];
    for (label, ids) in [
        ("missing_fts", &missing_fts),
        ("orphan_fts", &orphan_fts),
        ("missing_vec", &missing_vec),
        ("orphan_vec", &orphan_vec),
    ] {
        for id in ids {
            if sample.len() >= 5 {
                break;
            }
            sample.push(format!("{label}:{id}"));
        }
    }
    diag.drift_sample = sample;
    diag.stale_vec_model = conn
        .query_row(
            "SELECT COUNT(*) FROM route_vec
             WHERE content_hash IS NULL OR embed_model IS NULL OR embed_model != ?1
                OR embed_dims IS NULL OR embed_dims != ?2",
            rusqlite::params![
                smarttoken_core::embedding::EMBED_MODEL_ID,
                smarttoken_core::embedding::EMBED_DIMS
            ],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        .max(0) as usize;

    diag.db_size_bytes = fs::metadata(db_path).map(|m| m.len()).unwrap_or(0);
    diag.recall_logs = conn
        .query_row("SELECT COUNT(*) FROM recall_log", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap_or(0)
        .max(0) as usize;
    diag.eval_runs = conn
        .query_row("SELECT COUNT(*) FROM eval_run", [], |r| r.get::<_, i64>(0))
        .unwrap_or(0)
        .max(0) as usize;
    diag.oldest_recall = conn
        .query_row("SELECT MIN(created_at) FROM recall_log", [], |r| {
            r.get::<_, Option<String>>(0)
        })
        .ok()
        .flatten();
    let age_days = diag
        .oldest_recall
        .as_deref()
        .and_then(|ts| chrono::DateTime::parse_from_rfc3339(ts).ok())
        .map(|dt| {
            (chrono::Utc::now() - dt.with_timezone(&chrono::Utc))
                .num_days()
                .max(0)
        })
        .unwrap_or(0);
    let mut hints = vec![];
    if diag.recall_logs > 5000 || age_days > 30 {
        hints.push(format!(
            "recall_log has {} rows (oldest {} days); consider `smarttoken impact --prune-days 30`",
            diag.recall_logs, age_days
        ));
    }
    if diag.eval_runs > 100 {
        hints.push(format!(
            "eval_run has {} rows; prune keeps at most 100",
            diag.eval_runs
        ));
    }
    diag.prune_hint = if hints.is_empty() {
        None
    } else {
        Some(hints.join("; "))
    };
    Ok(diag)
}

/// Bounded plain-text doctor report (at most 12 lines).
fn format_doctor_lines(
    root: &Path,
    diag: &DoctorDiagnostics,
    rules_ok: bool,
    gui_ok: bool,
    agents_ok: bool,
) -> Vec<String> {
    let mut lines = vec!["SmartToken doctor".to_string()];
    lines.push(format!("  root            : {}", root.display()));
    if diag.db_exists {
        lines.push(format!(
            "  db              : ok ({} routes, {} paths)",
            diag.routes, diag.paths
        ));
    } else {
        lines.push("  db              : missing (run smarttoken init)".into());
    }
    lines.push(format!(
        "  integrity       : {}",
        if diag.integrity_ok {
            "ok".into()
        } else {
            format!("FAIL ({})", diag.integrity_detail)
        }
    ));
    let drift_ok = diag.missing_fts == 0
        && diag.orphan_fts == 0
        && diag.missing_vec == 0
        && diag.orphan_vec == 0
        && diag.stale_vec_model == 0;
    if drift_ok {
        lines.push(format!(
            "  drift           : ok (routes {} · fts {} · vec {})",
            diag.routes, diag.fts_rows, diag.vec_rows
        ));
    } else {
        lines.push(format!(
            "  drift           : routes/fts {} missing/{} orphan · routes/vec {} missing/{} orphan · stale model {} · sample: {}",
            diag.missing_fts,
            diag.orphan_fts,
            diag.missing_vec,
            diag.orphan_vec,
            diag.stale_vec_model,
            if diag.drift_sample.is_empty() {
                "none".to_string()
            } else {
                diag.drift_sample.join(", ")
            }
        ));
    }
    lines.push(format!(
        "  size            : {}",
        human_size(diag.db_size_bytes)
    ));
    lines.push(format!(
        "  prune           : {}",
        diag.prune_hint.clone().unwrap_or_else(|| format!(
            "none (recall logs {}, eval runs {})",
            diag.recall_logs, diag.eval_runs
        ))
    ));
    lines.push(format!(
        "  rules dir       : {}",
        if rules_ok { "ok" } else { "missing" }
    ));
    lines.push(format!(
        "  GUI build       : {}",
        if gui_ok {
            "ok"
        } else {
            "missing (cd web && npm run build)"
        }
    ));
    lines.push(format!(
        "  agents rule     : {}",
        if agents_ok {
            "ok"
        } else {
            "missing (run smarttoken setup)"
        }
    ));
    lines
}

fn write_if_missing(path: &PathBuf, content: &str) -> Result<bool, Box<dyn std::error::Error>> {
    if path.exists() {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(true)
}

fn cmd_init(root: &PathBuf, seed: bool) -> Result<(), Box<dyn std::error::Error>> {
    let store = Store::open(root)?;
    let base = root.join(".smarttoken");
    for (rel, content) in DEFAULT_RULES {
        write_if_missing(&base.join(rel), content)?;
    }
    write_if_missing(&base.join("config.toml"), CONFIG_TOML)?;
    write_if_missing(&base.join("routes").join("_template.md"), ROUTE_TEMPLATE)?;
    write_if_missing(
        &base.join("smarttoken.lock"),
        &format!(
            "engine = \"{}\"\nschema_version = 1\n",
            env!("CARGO_PKG_VERSION")
        ),
    )?;
    write_if_missing(
        &root.join(".gitignore"),
        ".smarttoken/data/\n.smarttoken/cache/\ntarget/\nnode_modules/\nweb/dist/\n",
    )?;
    write_if_missing(&root.join("AGENTS.md"), "# Agent rules\n")?;
    let agents = fs::read_to_string(root.join("AGENTS.md")).unwrap_or_default();
    if !agents.contains("smarttoken:start") {
        let mut f = fs::OpenOptions::new()
            .append(true)
            .open(root.join("AGENTS.md"))?;
        use std::io::Write;
        writeln!(f, "{AGENTS_BLOCK}")?;
    }
    let mut seeded = 0;
    if seed {
        seeded = seed::seed_routes(&store)?;
    }
    println!("SmartToken initialized at {}", root.display());
    println!("  routes dir : {}", store.routes_dir().display());
    println!(
        "  db         : {}",
        base.join("data/smarttoken.db").display()
    );
    println!("  seeded     : {seeded} routes");
    Ok(())
}

fn install_claude_project_hooks(
    root: &std::path::Path,
) -> Result<bool, Box<dyn std::error::Error>> {
    let path = root.join(".claude").join("settings.json");
    let mut doc: serde_json::Value = if path.is_file() {
        serde_json::from_str(&fs::read_to_string(&path)?)?
    } else {
        serde_json::json!({})
    };
    let root_s = root.to_string_lossy().replace('\\', "/");
    let start_cmd = format!("smarttoken --root \"{root_s}\" hook session-start --task \"$CLAUDE_PROJECT_DIR\" --budget 4000");
    let end_cmd = format!(
        "smarttoken --root \"{root_s}\" hook session-start --task \"session ended\" --budget 2000"
    );
    let hooks = doc
        .as_object_mut()
        .ok_or("settings.json root is not an object")?
        .entry("hooks")
        .or_insert_with(|| serde_json::json!({}));
    let hmap = hooks.as_object_mut().ok_or("hooks is not an object")?;
    let mut changed = false;
    for (event, cmd) in [("SessionStart", start_cmd), ("Stop", end_cmd)] {
        let arr = hmap.entry(event).or_insert_with(|| serde_json::json!([]));
        let arr = arr.as_array_mut().ok_or("hook event is not an array")?;
        let already = arr.iter().any(|v| {
            v.to_string().contains("smarttoken") && v.to_string().contains("hook session-start")
        });
        if !already {
            arr.push(serde_json::json!({ "hooks": [{ "type": "command", "command": cmd }] }));
            changed = true;
        }
    }
    if changed {
        fs::create_dir_all(path.parent().unwrap())?;
        if path.is_file() {
            let backup_dir = root.join(".smarttoken").join("backups");
            fs::create_dir_all(&backup_dir)?;
            let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
            fs::copy(
                &path,
                backup_dir.join(format!("claude-settings-{stamp}.json")),
            )?;
        }
        fs::write(&path, serde_json::to_string_pretty(&doc)?)?;
    }
    Ok(changed)
}

fn cmd_setup(root: &std::path::Path, with_hooks: bool) -> Result<(), Box<dyn std::error::Error>> {
    let base = root.join(".smarttoken");
    fs::create_dir_all(&base)?;
    let guide = r#"# Connect SmartToken to your agents

Engine binary: `smarttoken` (on PATH, or `~/.smarttoken/bin/smarttoken`).

## OpenCode / Claude Code / Codex / Antigravity / Cursor / Gemini CLI (stdio MCP)

Register a stdio MCP server in the client config:

    command: smarttoken
    args: ["mcp"]
    env: { SMARTTOKEN_ROOT: "<path to this repo>" }

Or run `smarttoken mcp` from the repo root (no env needed).

## Claude Desktop / desktop apps (HTTP MCP)

Start the local server:

    smarttoken serve --port 4317

Then point the desktop client at `http://127.0.0.1:4317/api/v1` or use the stdio bridge:

    command: smarttoken
    args: ["mcp"]
    env: { SMARTTOKEN_ROOT: "<path to this repo>" }

## Tools

- suggest_routes(query, persona?, max?) - up to 3 metadata-only route suggestions (id, problem_sig, status, tokens_estimated)
- recall_route(query, persona?, budget_tokens?) - call BEFORE coding
- get_route(id) - full detail on demand
- list_routes(status?)
- save_route(problem_sig, ...) - save draft after useful discovery
- report_outcome(id, kind, evidence) - verify requires non-empty evidence
- compact_estimate() / compact_apply() - deterministic compaction

## Rules

`AGENTS.md` contains the short rule block. Run `smarttoken doctor` to verify.
"#;
    fs::write(base.join("mcp-clients.md"), guide)?;
    let clients = base.join("clients");
    fs::create_dir_all(&clients)?;
    let stdio_cfg = serde_json::json!({
        "mcpServers": {
            "smarttoken": {
                "command": "smarttoken",
                "args": ["mcp"],
                "env": { "SMARTTOKEN_ROOT": root.to_string_lossy() }
            }
        }
    });
    fs::write(
        clients.join("opencode.json"),
        serde_json::to_string_pretty(&stdio_cfg)?,
    )?;
    fs::write(
        clients.join("claude.json"),
        serde_json::to_string_pretty(&stdio_cfg)?,
    )?;
    fs::write(
        clients.join("desktop.json"),
        serde_json::to_string_pretty(&stdio_cfg)?,
    )?;
    fs::write(
        clients.join("codex.toml"),
        format!(
            "[mcp_servers.smarttoken]\ncommand = \"smarttoken\"\nargs = [\"mcp\"]\nenv = {{ SMARTTOKEN_ROOT = \"{}\" }}\n",
            root.to_string_lossy().replace('\\', "\\\\")
        ),
    )?;
    fs::write(
        clients.join("antigravity.json"),
        serde_json::to_string_pretty(&stdio_cfg)?,
    )?;
    let hooks = clients.join("hooks");
    fs::create_dir_all(&hooks)?;
    let root_str = root.to_string_lossy().replace('\\', "/");
    fs::write(
        hooks.join("claude-settings.hooks.json"),
        serde_json::to_string_pretty(&serde_json::json!({
            "hooks": {
                "SessionStart": [{"hooks": [{"type": "command", "command": format!("smarttoken --root \"{root_str}\" hook session-start --task \"$CLAUDE_PROJECT_DIR\"")}]}],
                "Stop": [{"hooks": [{"type": "command", "command": format!("smarttoken --root \"{root_str}\" hook session-start --task \"session ended\" --budget 2000")}]}],
                "PreCompact": [{"hooks": [{"type": "command", "command": format!("smarttoken --root \"{root_str}\" hook pre-compact --task \"$CLAUDE_PROJECT_DIR\" --budget 2000")}]}]
            }
        }))?,
    )?;
    fs::write(
        hooks.join("session-start.sh"),
        format!("#!/usr/bin/env sh\n# Inject recalled routes at session start\nsmarttoken --root \"{root_str}\" hook session-start --task \"${{1:-$PWD}}\" --budget \"${{SMARTTOKEN_BUDGET:-4000}}\"\n"),
    )?;
    fs::write(
        hooks.join("session-start.ps1"),
        format!("param([string]$Task = (Get-Location).Path)\nsmarttoken --root \"{root_str}\" hook session-start --task $Task --budget 4000\n"),
    )?;
    fs::write(
        hooks.join("session-end.sh"),
        format!("#!/usr/bin/env sh\n# Save a draft route from a session payload file: $1\nsmarttoken --root \"{root_str}\" hook session-end --file \"$1\"\n"),
    )?;
    fs::write(
        hooks.join("session-end.ps1"),
        format!("param([Parameter(Mandatory=$true)][string]$File)\nsmarttoken --root \"{root_str}\" hook session-end --file $File\n"),
    )?;
    fs::write(
        hooks.join("pre-compact.sh"),
        format!("#!/usr/bin/env sh\n# Emit bounded route context before context compaction\nsmarttoken --root \"{root_str}\" hook pre-compact --task \"${{1:-$PWD}}\" --budget 2000\n"),
    )?;
    fs::write(
        hooks.join("pre-compact.ps1"),
        format!("param([string]$Task = (Get-Location).Path)\nsmarttoken --root \"{root_str}\" hook pre-compact --task $Task --budget 2000\n"),
    )?;
    fs::write(
        hooks.join("user-prompt.sh"),
        format!("#!/usr/bin/env sh\n# Opt-in advisory top-3 suggestions (strict profile or explicit SMARTTOKEN_HOOK_PROFILE=strict)\nsmarttoken --root \"{root_str}\" hook user-prompt --prompt \"${{1:-}}\"\n"),
    )?;
    fs::write(
        hooks.join("user-prompt.ps1"),
        format!("param([string]$Prompt = \"\")\nsmarttoken --root \"{root_str}\" hook user-prompt --prompt $Prompt\n"),
    )?;
    fs::write(
        hooks.join("README.md"),
        "# SmartToken lifecycle hooks\n\n- `session-start.*` prints recalled routes for the current task; inject into the agent session context.\n- `session-end.*` saves a draft route from a JSON payload (`RouteDraft` fields + optional `evidence`).\n- `pre-compact.*` emits up to 3 bounded routes to carry across context compaction.\n- `user-prompt.*` emits up to 3 advisory metadata suggestions (opt-in via strict profile).\n- `claude-settings.hooks.json` is a ready-to-merge snippet for Claude Code settings (`~/.claude/settings.json`).\n- Profiles: `SMARTTOKEN_HOOK_PROFILE=minimal|standard|strict` (minimal=session-start; standard adds session-end + pre-compact; strict adds user-prompt).\n- Disable hooks: `SMARTTOKEN_DISABLED_HOOKS=user-prompt,pre-compact` (comma list, `*` disables all).\n- Fail-open timeout: `SMARTTOKEN_HOOK_TIMEOUT_MS` (default 2000, clamp 50-30000).\n- `--dry-run` prints the planned action without opening the store or writing files/telemetry.\n- OpenCode/Codex/Antigravity: wire the scripts as plugin/tool hooks where supported, or rely on the AGENTS.md rule + MCP tools.\n- Hooks are opt-in; `setup` only writes these files under `.smarttoken/clients/hooks/` and never overwrites existing user hooks or MCP entries.\n",
    )?;
    let agents_path = root.join("AGENTS.md");
    if !agents_path.exists() {
        fs::write(&agents_path, "# Agent rules\n")?;
    }
    let agents = fs::read_to_string(&agents_path)?;
    if !agents.contains("smarttoken:start") {
        let mut f = fs::OpenOptions::new().append(true).open(&agents_path)?;
        use std::io::Write;
        writeln!(f, "{AGENTS_BLOCK}")?;
    }
    println!("Wrote {}", base.join("mcp-clients.md").display());
    println!("AGENTS.md rule block present.");
    if with_hooks {
        let changed = install_claude_project_hooks(root)?;
        println!(
            "Claude project hooks: {}",
            if changed {
                "installed/updated"
            } else {
                "unchanged"
            }
        );
    }
    Ok(())
}

fn cmd_doctor(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let db_path = root.join(".smarttoken/data/smarttoken.db");
    let diag = run_doctor_diagnostics(&db_path).map_err(std::io::Error::other)?;
    let rules_ok = root.join(".smarttoken/rules").is_dir();
    let gui_ok = root.join("web/dist/index.html").is_file();
    let agents_ok = fs::read_to_string(root.join("AGENTS.md"))
        .unwrap_or_default()
        .contains("smarttoken:start");
    for line in format_doctor_lines(root, &diag, rules_ok, gui_ok, agents_ok) {
        println!("{line}");
    }
    Ok(())
}

fn print_usage() {
    println!(
        "smarttoken {} - local route memory for coding agents\n\nCommands:\n  init [--no-seed]             initialize .smarttoken in repo (seeds 10 sample routes)\n  setup [--hooks]              write MCP client guide + AGENTS.md rule block (+ project Claude hooks)\n  doctor                       read-only diagnostics (integrity, drift, size, prune hints)\n  serve [--port 4317]          start HTTP API + GUI server\n  mcp                          run MCP stdio server\n  route list [--status S]\n  route add --sig T [--task T] [--stack a,b] [--persona a,b] [--verify CMD] [--body TEXT]\n  route find <query> [--persona P] [--budget N] [--scope S]\n  route feedback <id> <kind> [--evidence TEXT] [--persona P]\n  route promote <id>           evidence-gated promotion to verified\n  route prune [--threshold 0.35] [--apply]\n  route evolve                 recompute confidence and lifecycle transitions\n  vault export <dir> [--status S] [--scope S]\n  vault import <dir> [--overwrite]\n                               portable markdown+JSON bundle with SHA-256 manifest\n  compact [--apply]            deterministic compaction estimate / apply\n  compact --model M --base-url URL --budget-tokens N [--apply]\n                               optional high-IQ LLM compaction (user-triggered)\n  eval [--file evals/golden.json] [--gate baseline.json] [--synthetic N]\n  impact [--prune-days N]      print local impact telemetry JSON (optionally prune old logs)\n  hook session-start [--task T] [--persona P] [--json] [--dry-run]\n  hook session-end --file payload.json | --sig T [--evidence E] [--dry-run]\n  hook pre-compact [--task T] [--budget N] [--dry-run]\n  hook user-prompt --prompt T | --task T [--json] [--dry-run]\n                               profiles: SMARTTOKEN_HOOK_PROFILE=minimal|standard|strict,\n                               SMARTTOKEN_DISABLED_HOOKS=a,b, SMARTTOKEN_HOOK_TIMEOUT_MS=2000\n  startup status|enable|disable  manage auto-start on login (default off, removable)\n  runtime status|pause|resume|stop|quit [--port 4317]\n                               control running server automation and process\n  proxy [--port 4318] --upstream URL [--timeout-ms 50]\n  acs preflight|install|sync|status|verify|uninstall\n                               safe coexistence with ACS (Agnostic Config Suites)\n  version\n\nGlobal: --root <repo>",
        env!("CARGO_PKG_VERSION")
    );
}

#[tokio::main]
async fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let root = repo_root(&mut args);
    let cmd = args.first().cloned().unwrap_or_default();
    let rest: Vec<String> = args.iter().skip(1).cloned().collect();
    let result: Result<(), Box<dyn std::error::Error>> = match cmd.as_str() {
        "" | "help" | "--help" | "-h" => {
            print_usage();
            Ok(())
        }
        "version" | "--version" => {
            println!("smarttoken {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "init" => cmd_init(&root, !rest.iter().any(|a| a == "--no-seed")),
        "setup" => cmd_setup(&root, rest.iter().any(|a| a == "--hooks")),
        "doctor" => cmd_doctor(&root),
        "compact" => (|| -> Result<(), Box<dyn std::error::Error>> {
            let store = Store::open(&root)?;
            let apply = rest.iter().any(|a| a == "--apply");
            if let Some(model) = flag(&rest, "--model") {
                let base_url = flag(&rest, "--base-url")
                    .or_else(|| std::env::var("SMARTTOKEN_LLM_BASE_URL").ok())
                    .unwrap_or_else(|| "https://api.openai.com/v1".into());
                let key_env =
                    flag(&rest, "--api-key-env").unwrap_or_else(|| "SMARTTOKEN_LLM_API_KEY".into());
                let api_key = std::env::var(&key_env).unwrap_or_default();
                let budget: usize = flag(&rest, "--budget-tokens")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(160000);
                let res =
                    llm::compact_with_llm(&store, &model, &base_url, &api_key, budget, apply)?;
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else if apply {
                let res = store.compact_apply()?;
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                let est = store.compact_estimate()?;
                println!("{}", serde_json::to_string_pretty(&est)?);
            }
            Ok(())
        })(),
        "eval" => (|| -> Result<(), Box<dyn std::error::Error>> {
            if let Some(n) = flag(&rest, "--synthetic").and_then(|v| v.parse::<usize>().ok()) {
                let nanos = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0);
                let dir = std::env::temp_dir().join(format!("smarttoken-eval-synthetic-{nanos}"));
                fs::create_dir_all(&dir)?;
                let report = {
                    let store = Store::open(&dir)?;
                    let (drafts, cases) = eval::synthetic_library(n);
                    for d in drafts {
                        store.add_route(d)?;
                    }
                    eval::evaluate(&store, &cases).map_err(std::io::Error::other)?
                };
                let _ = fs::remove_dir_all(&dir);
                println!("{}", serde_json::to_string_pretty(&report)?);
                return Ok(());
            }
            let store = Store::open(&root)?;
            let file = flag(&rest, "--file").unwrap_or_else(|| "evals/golden.json".into());
            let path = if std::path::Path::new(&file).is_absolute() {
                PathBuf::from(&file)
            } else {
                root.join(&file)
            };
            let text = fs::read_to_string(&path)?;
            let cases: Vec<eval::GoldenCase> = serde_json::from_str(&text)?;
            let report = eval::evaluate(&store, &cases).map_err(std::io::Error::other)?;
            let mut out = serde_json::to_value(&report)?;
            let mut gate_passed = true;
            if let Some(gate_file) = flag(&rest, "--gate") {
                let gate_path = if std::path::Path::new(&gate_file).is_absolute() {
                    PathBuf::from(&gate_file)
                } else {
                    root.join(&gate_file)
                };
                let baseline: serde_json::Value =
                    serde_json::from_str(&fs::read_to_string(&gate_path)?)?;
                let gate = eval::check_gate(&report, &baseline, eval::DEFAULT_GATE_TOLERANCE);
                gate_passed = gate.passed;
                out["gate"] = serde_json::to_value(&gate)?;
            }
            store.record_eval_run(&eval::to_record(&report, gate_passed))?;
            println!("{}", serde_json::to_string_pretty(&out)?);
            if !gate_passed {
                return Err(
                    "eval gate failed: ranked-quality metric dropped below baseline".into(),
                );
            }
            Ok(())
        })(),
        "impact" => (|| -> Result<(), Box<dyn std::error::Error>> {
            let store = Store::open(&root)?;
            if let Some(days) = flag(&rest, "--prune-days").and_then(|v| v.parse::<i64>().ok()) {
                let (recalls, evals) = store.prune_telemetry(days)?;
                eprintln!("pruned {recalls} recall logs and {evals} eval runs (keep {days} days)");
            }
            let report = store.impact()?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            Ok(())
        })(),
        "hook" => {
            (|| -> Result<(), Box<dyn std::error::Error>> {
                let hook = rest
                    .first()
                    .map(|s| s.as_str())
                    .unwrap_or("session-start")
                    .to_lowercase();
                if !matches!(
                    hook.as_str(),
                    "session-start" | "session-end" | "pre-compact" | "user-prompt"
                ) {
                    eprintln!("unknown hook: {hook}");
                    return Ok(());
                }
                let profile = flag(&rest, "--profile")
                    .and_then(|p| HookProfile::parse(&p))
                    .unwrap_or_else(HookProfile::from_env);
                let stdin_payload = read_hook_stdin(&rest);
                let rest = augment_hook_args(&hook, &rest, stdin_payload.as_ref());
                let disabled = disabled_hooks_from_env();
                let dry_run = rest.iter().any(|a| a == "--dry-run");
                match hook_gate(&hook, profile, &disabled) {
                    HookGate::SkipDisabled => {
                        if dry_run {
                            println!("dry-run: hook {hook} skipped (disabled by SMARTTOKEN_DISABLED_HOOKS)");
                        }
                        return Ok(());
                    }
                    HookGate::SkipProfile => {
                        if dry_run {
                            println!(
                                "dry-run: hook {hook} skipped (profile {} does not enable it)",
                                profile.label()
                            );
                        }
                        return Ok(());
                    }
                    HookGate::Run => {}
                }
                if dry_run {
                    println!("{}", hook_dry_run_plan(&hook, &rest));
                    return Ok(());
                }
                let timeout_ms = hook_timeout_ms();
                let root_c = root.clone();
                let rest_c = rest.clone();
                let hook_c = hook.clone();
                let outcome =
                    run_with_timeout(timeout_ms, move || execute_hook(&root_c, &hook_c, &rest_c));
                match outcome {
                    Ok(Ok(out)) => {
                        if !out.is_empty() {
                            println!("{out}");
                        }
                    }
                    Ok(Err(e)) => eprintln!("smarttoken hook {hook}: {e} (fail-open)"),
                    Err(()) => eprintln!(
                        "smarttoken hook {hook}: timed out after {timeout_ms} ms (fail-open)"
                    ),
                }
                Ok(())
            })()
        }
        "vault" => (|| -> Result<(), Box<dyn std::error::Error>> {
            let store = Store::open(&root)?;
            let sub = rest.first().map(|s| s.as_str()).unwrap_or("export");
            let dir_arg = rest.get(1).cloned().unwrap_or_default();
            if dir_arg.is_empty() {
                return Err("usage: smarttoken vault export|import <dir>".into());
            }
            let dir = if std::path::Path::new(&dir_arg).is_absolute() {
                PathBuf::from(&dir_arg)
            } else {
                root.join(&dir_arg)
            };
            match sub {
                "export" => {
                    let filter = smarttoken_core::VaultFilter {
                        status: flag(&rest, "--status"),
                        scope: flag(&rest, "--scope"),
                    };
                    let manifest = store.export_vault(&dir, &filter)?;
                    println!("{}", serde_json::to_string_pretty(&manifest)?);
                }
                "import" => {
                    let overwrite = rest.iter().any(|a| a == "--overwrite");
                    let report = store.import_vault(&dir, overwrite)?;
                    println!("{}", serde_json::to_string_pretty(&report)?);
                }
                other => {
                    return Err(format!("unknown vault subcommand: {other} (export|import)").into())
                }
            }
            Ok(())
        })(),
        "acs" => (|| -> Result<(), Box<dyn std::error::Error>> {
            let sub = rest.first().map(|s| s.as_str()).unwrap_or("status");
            let out = match sub {
                "preflight" => acs::preflight(&root)?,
                "install" => acs::install(&root).map_err(std::io::Error::other)?,
                "sync" => acs::sync(&root).map_err(std::io::Error::other)?,
                "status" => acs::status(&root).map_err(std::io::Error::other)?,
                "verify" => acs::verify(&root).map_err(std::io::Error::other)?,
                "uninstall" => acs::uninstall(&root).map_err(std::io::Error::other)?,
                other => return Err(format!("unknown acs subcommand: {other} (preflight|install|sync|status|verify|uninstall)").into()),
            };
            println!("{}", serde_json::to_string_pretty(&out)?);
            Ok(())
        })(),
        "proxy" => {
            let res: Result<(), Box<dyn std::error::Error>> = async {
                let store = Arc::new(Mutex::new(Store::open(&root)?));
                let port: u16 = flag(&rest, "--port")
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(4318);
                let upstream =
                    flag(&rest, "--upstream").unwrap_or_else(|| "http://127.0.0.1:8080".into());
                let timeout_ms: u64 = flag(&rest, "--timeout-ms")
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(50);
                proxy::run_proxy(store, port, upstream, timeout_ms).await
            }
            .await;
            res
        }
        "route" => (|| -> Result<(), Box<dyn std::error::Error>> {
            let store = Store::open(&root)?;
            match rest.first().map(|s| s.as_str()).unwrap_or("list") {
                "list" => {
                    let status = flag(&rest, "--status");
                    let routes: Vec<_> = store
                        .list_routes()?
                        .into_iter()
                        .filter(|r| status.as_ref().map(|s| s == &r.status).unwrap_or(true))
                        .collect();
                    for r in routes {
                        println!(
                            "{:<24} {:<10} {:<10} {}",
                            r.id, r.status, r.task_type, r.problem_sig
                        );
                    }
                }
                "add" => {
                    let draft = RouteDraft {
                        problem_sig: flag(&rest, "--sig").unwrap_or_default(),
                        task_type: flag(&rest, "--task").unwrap_or_default(),
                        stack: flag(&rest, "--stack")
                            .map(|s| {
                                s.split(',')
                                    .map(|x| x.trim().to_string())
                                    .filter(|x| !x.is_empty())
                                    .collect()
                            })
                            .unwrap_or_default(),
                        tool_version: flag(&rest, "--tool-version").unwrap_or_default(),
                        persona: flag(&rest, "--persona")
                            .map(|s| {
                                s.split(',')
                                    .map(|x| x.trim().to_string())
                                    .filter(|x| !x.is_empty())
                                    .collect()
                            })
                            .unwrap_or_default(),
                        scope: flag(&rest, "--scope").unwrap_or_default(),
                        source: "cli".into(),
                        verify_cmd: flag(&rest, "--verify").unwrap_or_default(),
                        body: flag(&rest, "--body").unwrap_or_default(),
                    };
                    let r = store.add_route(draft)?;
                    println!("{}", serde_json::to_string_pretty(&r)?);
                }
                "find" => {
                    let query = rest.get(1).cloned().unwrap_or_default();
                    let q = RecallQuery {
                        query,
                        persona: flag(&rest, "--persona"),
                        scope: flag(&rest, "--scope"),
                        budget_tokens: flag(&rest, "--budget").and_then(|v| v.parse().ok()),
                        limit: flag(&rest, "--limit").and_then(|v| v.parse().ok()),
                    };
                    let res = store.recall(&q)?;
                    println!("{}", serde_json::to_string_pretty(&res)?);
                }
                "feedback" => {
                    let id = rest.get(1).cloned().unwrap_or_default();
                    let kind = rest.get(2).cloned().unwrap_or_default();
                    let evidence = flag(&rest, "--evidence").unwrap_or_default();
                    let persona = flag(&rest, "--persona");
                    let ev = store.record_event(&id, &kind, persona.as_deref(), &evidence)?;
                    println!("{}", serde_json::to_string_pretty(&ev)?);
                }
                "promote" => {
                    let id = rest.get(1).cloned().unwrap_or_default();
                    let route = store.promote_route(&id, chrono::Utc::now())?;
                    println!("{}", serde_json::to_string_pretty(&route)?);
                }
                "prune" => {
                    let threshold = flag(&rest, "--threshold")
                        .and_then(|v| v.parse::<f64>().ok())
                        .unwrap_or(0.35);
                    let apply = rest.iter().any(|a| a == "--apply");
                    let report = store.prune_routes(chrono::Utc::now(), threshold, apply)?;
                    println!("{}", serde_json::to_string_pretty(&report)?);
                }
                "evolve" => {
                    let report = store.evolve_routes(chrono::Utc::now())?;
                    println!("{}", serde_json::to_string_pretty(&report)?);
                }
                other => {
                    eprintln!("unknown route subcommand: {other}");
                }
            }
            Ok(())
        })(),
        "startup" => (|| -> Result<(), Box<dyn std::error::Error>> {
            let sub = rest.first().map(|s| s.as_str()).unwrap_or("status");
            let status = match sub {
                "status" => startup::status(&root, startup::AUTOSTART_PORT),
                "enable" => startup::set_enabled(true, &root, startup::AUTOSTART_PORT)
                    .map_err(std::io::Error::other)?,
                "disable" => startup::set_enabled(false, &root, startup::AUTOSTART_PORT)
                    .map_err(std::io::Error::other)?,
                other => {
                    return Err(format!(
                        "unknown startup subcommand: {other} (status|enable|disable)"
                    )
                    .into())
                }
            };
            println!("{}", serde_json::to_string_pretty(&status)?);
            Ok(())
        })(),
        "runtime" => (|| -> Result<(), Box<dyn std::error::Error>> {
            let sub = rest.first().map(|s| s.as_str()).unwrap_or("status");
            let port = flag(&rest, "--port").unwrap_or_else(|| "4317".into());
            let base = format!("http://127.0.0.1:{port}");
            let (method, path) = match sub {
                "status" => ("GET", "/api/v1/status"),
                "pause" => ("POST", "/api/v1/runtime/pause"),
                "resume" => ("POST", "/api/v1/runtime/resume"),
                "stop" => ("POST", "/api/v1/runtime/stop"),
                "quit" => ("POST", "/api/v1/runtime/quit"),
                other => {
                    return Err(format!(
                        "unknown runtime subcommand: {other} (status|pause|resume|stop|quit)"
                    )
                    .into())
                }
            };
            let mut req = ureq::request(method, &format!("{base}{path}"));
            if let Ok(token) = std::env::var("SMARTTOKEN_TOKEN") {
                if !token.is_empty() {
                    req = req.set("Authorization", &format!("Bearer {token}"));
                }
            }
            let value: serde_json::Value = match req.call() {
                Ok(resp) => resp.into_json().map_err(|e| e.to_string())?,
                Err(ureq::Error::Status(code, resp)) => {
                    return Err(format!(
                        "runtime HTTP {code}: {}",
                        resp.into_string().unwrap_or_default()
                    )
                    .into())
                }
                Err(e) => return Err(format!("runtime unreachable at {base}: {e}").into()),
            };
            println!("{}", serde_json::to_string_pretty(&value)?);
            Ok(())
        })(),
        "serve" => {
            let res: Result<(), Box<dyn std::error::Error>> = async {
                let store = Store::open(&root)?;
                let port: u16 = flag(&rest, "--port")
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(4317);
                let state = Arc::new(Mutex::new(store));
                let app = server::router(state);
                let addr = format!("127.0.0.1:{port}");
                let listener = tokio::net::TcpListener::bind(&addr).await?;
                println!("SmartToken GUI + API: http://{addr}");
                axum::serve(listener, app)
                    .with_graceful_shutdown(server::shutdown_signal())
                    .await?;
                Ok(())
            }
            .await;
            res
        }
        "mcp" => (|| -> Result<(), Box<dyn std::error::Error>> {
            let store = Arc::new(Mutex::new(Store::open(&root)?));
            mcp::run_mcp(store)?;
            Ok(())
        })(),
        other => {
            eprintln!("unknown command: {other}\n");
            print_usage();
            std::process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("smarttoken-main-{tag}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn seed_cors(store: &Store, count: usize) {
        for i in 0..count {
            store
                .add_route(RouteDraft {
                    problem_sig: format!("CORS preflight express failure {i}"),
                    task_type: "bugfix".into(),
                    stack: vec!["node".into(), "express".into()],
                    tool_version: String::new(),
                    persona: vec!["coder".into()],
                    scope: "project".into(),
                    source: "test".into(),
                    verify_cmd: "curl -i".into(),
                    body: format!("fix cors preflight headers in express middleware {i}"),
                })
                .unwrap();
        }
    }

    #[test]
    fn stdin_hook_payload_augments_args_without_overriding_flags() {
        let payload = serde_json::json!({ "prompt": "fix cors preflight", "cwd": "D:\\repo" });
        let args = vec!["--profile".to_string(), "strict".to_string()];
        let out = augment_hook_args("user-prompt", &args, Some(&payload));
        assert!(out
            .windows(2)
            .any(|w| w[0] == "--prompt" && w[1] == "fix cors preflight"));
        let explicit = vec!["--prompt".to_string(), "explicit".to_string()];
        let kept = augment_hook_args("user-prompt", &explicit, Some(&payload));
        assert_eq!(kept, explicit);
        let task_payload = serde_json::json!({ "cwd": "D:\\repo" });
        let ses = augment_hook_args("session-start", &[], Some(&task_payload));
        assert!(ses
            .windows(2)
            .any(|w| w[0] == "--task" && w[1] == "D:\\repo"));
        assert_eq!(augment_hook_args("user-prompt", &args, None), args);
    }

    #[test]
    fn hook_profiles_and_gate_rules() {
        assert_eq!(HookProfile::parse("Minimal"), Some(HookProfile::Minimal));
        assert_eq!(HookProfile::parse("standard"), Some(HookProfile::Standard));
        assert_eq!(HookProfile::parse("strict"), Some(HookProfile::Strict));
        assert_eq!(HookProfile::parse("unknown"), None);
        assert!(HookProfile::Minimal.allows("session-start"));
        assert!(!HookProfile::Minimal.allows("session-end"));
        assert!(!HookProfile::Minimal.allows("user-prompt"));
        assert!(HookProfile::Standard.allows("pre-compact"));
        assert!(!HookProfile::Standard.allows("user-prompt"));
        assert!(HookProfile::Strict.allows("user-prompt"));

        let disabled = parse_disabled_hooks("user-prompt, pre-compact ,, ");
        assert_eq!(disabled, vec!["user-prompt", "pre-compact"]);
        assert_eq!(
            hook_gate("pre-compact", HookProfile::Strict, &disabled),
            HookGate::SkipDisabled
        );
        assert_eq!(
            hook_gate("user-prompt", HookProfile::Standard, &[]),
            HookGate::SkipProfile
        );
        assert_eq!(
            hook_gate("user-prompt", HookProfile::Strict, &[]),
            HookGate::Run
        );
        assert_eq!(
            hook_gate("session-start", HookProfile::Strict, &["*".into()]),
            HookGate::SkipDisabled
        );
    }

    #[test]
    fn hook_timeout_fails_open() {
        let fast = run_with_timeout(2000, || 42u32);
        assert_eq!(fast, Ok(42));
        let slow = run_with_timeout(20, || {
            std::thread::sleep(std::time::Duration::from_millis(250));
            7u32
        });
        assert_eq!(slow, Err(()));
    }

    #[test]
    fn hook_dry_run_prints_plan_without_side_effects() {
        let root = tmp_root("hook-dry");
        let rest = vec!["--task".to_string(), "cors preflight".to_string()];
        let plan = hook_dry_run_plan("pre-compact", &rest);
        assert!(plan.contains("dry-run"));
        assert!(plan.contains("pre-compact"));
        let prompt = vec!["--prompt".to_string(), "cors".to_string()];
        assert!(hook_dry_run_plan("user-prompt", &prompt).contains("advisory"));
        let sig = vec!["--sig".to_string(), "draft".to_string()];
        assert!(hook_dry_run_plan("session-end", &sig).contains("no files or DB writes"));
        assert!(
            !root.join(".smarttoken").exists(),
            "dry-run planning must not touch the store"
        );
    }

    #[test]
    fn hook_pre_compact_and_user_prompt_are_bounded() {
        let root = tmp_root("hook-bounded");
        {
            let store = Store::open(&root).unwrap();
            seed_cors(&store, 5);
        }
        let prompt = vec![
            "--prompt".to_string(),
            "cors preflight express".to_string(),
            "--json".to_string(),
        ];
        let json_out = execute_hook(&root, "user-prompt", &prompt).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json_out).unwrap();
        let suggestions = parsed["suggestions"].as_array().unwrap();
        assert!(!suggestions.is_empty() && suggestions.len() <= 3);
        for s in suggestions {
            assert!(s["problem_sig"].as_str().unwrap().chars().count() <= 120);
        }

        let text = execute_hook(
            &root,
            "user-prompt",
            &["--prompt".into(), "cors preflight express".into()],
        )
        .unwrap();
        assert!(text.lines().count() <= 4, "header + at most 3 suggestions");

        let compact = execute_hook(
            &root,
            "pre-compact",
            &["--task".into(), "cors preflight express".into()],
        )
        .unwrap();
        assert!(compact.chars().count() <= 4000);
        assert!(compact.matches("\n\n## [").count() <= 3);

        let empty = execute_hook(&root, "user-prompt", &["--prompt".into(), "  ".into()]).unwrap();
        assert!(empty.is_empty());
    }

    #[test]
    fn paused_store_skips_hooks_but_keeps_manual_cli_recall() {
        let root = tmp_root("hook-pause");
        {
            let store = Store::open(&root).unwrap();
            seed_cors(&store, 2);
            store.set_paused(true).unwrap();
        }
        let out = execute_hook(
            &root,
            "session-start",
            &["--task".into(), "cors preflight".into()],
        )
        .unwrap();
        assert!(out.is_empty(), "paused hooks must emit nothing (fail-open)");
        let store = Store::open(&root).unwrap();
        let manual = store
            .recall(&RecallQuery {
                query: "cors preflight".into(),
                ..Default::default()
            })
            .unwrap();
        assert!(
            !manual.hits.is_empty(),
            "manual CLI recall still works while automation is paused"
        );
    }

    #[test]
    fn installer_preserves_existing_hooks_and_mcp() {
        let root = tmp_root("installer");
        let claude = root.join(".claude");
        fs::create_dir_all(&claude).unwrap();
        let settings_path = claude.join("settings.json");
        let existing = serde_json::json!({
            "mcpServers": { "other": { "command": "other-server" } },
            "hooks": {
                "SessionStart": [{ "hooks": [{ "type": "command", "command": "user-custom-hook" }] }],
                "CustomEvent": [{ "hooks": [{ "type": "command", "command": "keep-me" }] }]
            }
        });
        fs::write(
            &settings_path,
            serde_json::to_string_pretty(&existing).unwrap(),
        )
        .unwrap();

        assert!(install_claude_project_hooks(&root).unwrap());
        let after: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&settings_path).unwrap()).unwrap();
        assert_eq!(after["mcpServers"]["other"]["command"], "other-server");
        assert_eq!(
            after["hooks"]["CustomEvent"][0]["hooks"][0]["command"],
            "keep-me"
        );
        let session = after["hooks"]["SessionStart"].as_array().unwrap();
        assert!(session
            .iter()
            .any(|v| v.to_string().contains("user-custom-hook")));
        assert!(session
            .iter()
            .any(|v| v.to_string().contains("hook session-start")));
        assert!(root.join(".smarttoken/backups").is_dir());

        // Second run is idempotent and does not duplicate smarttoken entries.
        assert!(!install_claude_project_hooks(&root).unwrap());
        let again: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&settings_path).unwrap()).unwrap();
        assert_eq!(
            again["hooks"]["SessionStart"].as_array().unwrap().len(),
            session.len()
        );
    }

    #[test]
    fn doctor_diagnostics_read_only_bounded() {
        let root = tmp_root("doctor");
        let db_path = root.join(".smarttoken/data/smarttoken.db");
        let missing = run_doctor_diagnostics(&db_path).unwrap();
        assert!(!missing.db_exists);
        let lines = format_doctor_lines(&root, &missing, false, false, false);
        assert!(lines.iter().any(|l| l.contains("missing")));

        {
            let store = Store::open(&root).unwrap();
            seed_cors(&store, 7);
            store
                .conn
                .execute(
                    "INSERT INTO recall_log(query, tokens_used, budget_tokens, hits, candidates,
                        baseline_tokens, latency_us, created_at)
                     VALUES('old', 1, 1, 0, 0, 0, 100, '2000-01-01T00:00:00+00:00')",
                    [],
                )
                .unwrap();
        }
        let before = fs::read(&db_path).unwrap();
        let diag = run_doctor_diagnostics(&db_path).unwrap();
        assert!(diag.db_exists);
        assert!(diag.integrity_ok, "{}", diag.integrity_detail);
        assert_eq!(diag.routes, 7);
        assert_eq!(diag.missing_fts, 0);
        assert_eq!(diag.missing_vec, 0);
        assert_eq!(diag.stale_vec_model, 0);
        assert!(diag.db_size_bytes > 0);
        assert!(diag
            .prune_hint
            .as_deref()
            .unwrap_or_default()
            .contains("--prune-days"));
        let after = fs::read(&db_path).unwrap();
        assert_eq!(before, after, "doctor diagnostics must be read-only");

        // Simulate drift: delete FTS rows, then re-check bounded sample.
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute("DELETE FROM routes_fts", []).unwrap();
        }
        let drifted = run_doctor_diagnostics(&db_path).unwrap();
        assert_eq!(drifted.missing_fts, 7);
        assert!(drifted.drift_sample.len() <= 5);
        let report = format_doctor_lines(&root, &drifted, true, true, true);
        assert!(report.len() <= 12);
        let joined = report.join("\n");
        for section in ["integrity", "drift", "size", "prune"] {
            assert!(joined.contains(section), "missing doctor section {section}");
        }
    }
}
