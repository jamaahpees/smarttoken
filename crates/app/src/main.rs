mod acs;
mod eval;
mod llm;
mod mcp;
mod proxy;
mod seed;
mod server;

use std::fs;
use std::path::PathBuf;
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
    let mut root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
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
                "Stop": [{"hooks": [{"type": "command", "command": format!("smarttoken --root \"{root_str}\" hook session-start --task \"session ended\" --budget 2000")}]}]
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
        hooks.join("README.md"),
        "# SmartToken lifecycle hooks\n\n- `session-start.*` prints recalled routes for the current task; inject into the agent session context.\n- `session-end.*` saves a draft route from a JSON payload (`RouteDraft` fields + optional `evidence`).\n- `claude-settings.hooks.json` is a ready-to-merge snippet for Claude Code settings (`~/.claude/settings.json`).\n- OpenCode/Codex/Antigravity: wire the scripts as plugin/tool hooks where supported, or rely on the AGENTS.md rule + MCP tools.\n- Hooks are opt-in; `setup` only writes these files under `.smarttoken/clients/hooks/`.\n",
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

fn cmd_doctor(root: &PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    let store = Store::open(root)?;
    let routes = store.list_routes()?;
    let paths = store.list_paths()?;
    let dist = root.join("web").join("dist").join("index.html");
    println!("SmartToken doctor");
    println!("  root            : {}", root.display());
    println!(
        "  db              : ok ({} routes, {} paths)",
        routes.len(),
        paths.len()
    );
    println!(
        "  rules dir       : {}",
        if root.join(".smarttoken/rules").is_dir() {
            "ok"
        } else {
            "missing"
        }
    );
    println!(
        "  GUI build       : {}",
        if dist.is_file() {
            "ok"
        } else {
            "missing (cd web && npm run build)"
        }
    );
    println!(
        "  agents rule     : {}",
        if fs::read_to_string(root.join("AGENTS.md"))
            .unwrap_or_default()
            .contains("smarttoken:start")
        {
            "ok"
        } else {
            "missing (run smarttoken setup)"
        }
    );
    Ok(())
}

fn print_usage() {
    println!(
        "smarttoken {} - local route memory for coding agents\n\nCommands:\n  init [--no-seed]             initialize .smarttoken in repo (seeds 10 sample routes)\n  setup [--hooks]              write MCP client guide + AGENTS.md rule block (+ project Claude hooks)\n  doctor                       check install state\n  serve [--port 4317]          start HTTP API + GUI server\n  mcp                          run MCP stdio server\n  route list [--status S]\n  route add --sig T [--task T] [--stack a,b] [--persona a,b] [--verify CMD] [--body TEXT]\n  route find <query> [--persona P] [--budget N] [--scope S]\n  route feedback <id> <kind> [--evidence TEXT] [--persona P]\n  compact [--apply]            deterministic compaction estimate / apply\n  compact --model M --base-url URL --budget-tokens N [--apply]\n                               optional high-IQ LLM compaction (user-triggered)\n  eval [--file evals/golden.json] [--gate baseline.json] [--synthetic N]
  impact [--prune-days N]      print local impact telemetry JSON (optionally prune old logs)\n  hook session-start [--task T] [--persona P] [--json]\n  hook session-end --file payload.json | --sig T [--evidence E]\n  proxy [--port 4318] --upstream URL [--timeout-ms 50]\n  acs preflight|install|sync|status|verify|uninstall\n                               safe coexistence with ACS (Agnostic Config Suites)\n  version\n\nGlobal: --root <repo>",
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
        "hook" => (|| -> Result<(), Box<dyn std::error::Error>> {
            let store = Store::open(&root)?;
            match rest.first().map(|s| s.as_str()).unwrap_or("session-start") {
                "session-start" => {
                    let task = flag(&rest, "--task").unwrap_or_default();
                    let q = RecallQuery {
                        query: task,
                        persona: flag(&rest, "--persona"),
                        scope: flag(&rest, "--scope"),
                        budget_tokens: flag(&rest, "--budget").and_then(|v| v.parse().ok()),
                        limit: flag(&rest, "--limit").and_then(|v| v.parse().ok()),
                    };
                    let res = store.recall(&q)?;
                    if rest.iter().any(|a| a == "--json") {
                        println!("{}", serde_json::to_string_pretty(&res)?);
                    } else {
                        println!(
                            "# SmartToken recall ({} tokens used / {})",
                            res.tokens_used, res.budget_tokens
                        );
                        for h in &res.hits {
                            println!(
                                "\n## {} [{:.2}] {}\nverify: {}\n{}",
                                h.route.problem_sig,
                                h.score,
                                h.route.id,
                                h.route.verify_cmd,
                                h.route.body.chars().take(800).collect::<String>()
                            );
                        }
                    }
                }
                "session-end" => {
                    let payload: RouteDraft = if let Some(f) = flag(&rest, "--file") {
                        serde_json::from_str(&fs::read_to_string(&f)?)?
                    } else {
                        RouteDraft {
                            problem_sig: flag(&rest, "--sig").unwrap_or_default(),
                            task_type: flag(&rest, "--task-type").unwrap_or_default(),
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
                            source: "hook".into(),
                            verify_cmd: flag(&rest, "--verify").unwrap_or_default(),
                            body: flag(&rest, "--body").unwrap_or_default(),
                        }
                    };
                    let r = store.add_route(payload)?;
                    if let Some(ev) = flag(&rest, "--evidence") {
                        if !ev.trim().is_empty() {
                            store.record_event(&r.id, "testing", None, &ev)?;
                        }
                    }
                    println!("{}", serde_json::to_string_pretty(&r)?);
                }
                other => eprintln!("unknown hook: {other}"),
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
                other => {
                    eprintln!("unknown route subcommand: {other}");
                }
            }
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
                axum::serve(listener, app).await?;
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
