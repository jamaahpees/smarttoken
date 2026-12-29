mod mcp;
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

fn cmd_setup(root: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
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
        "smarttoken {} - local route memory for coding agents\n\nCommands:\n  init [--no-seed]             initialize .smarttoken in repo (seeds 10 sample routes)\n  setup                        write MCP client guide + AGENTS.md rule block\n  doctor                       check install state\n  serve [--port 4317]          start HTTP API + GUI server\n  mcp                          run MCP stdio server\n  route list [--status S]\n  route add --sig T [--task T] [--stack a,b] [--persona a,b] [--verify CMD] [--body TEXT]\n  route find <query> [--persona P] [--budget N] [--scope S]\n  route feedback <id> <kind> [--evidence TEXT] [--persona P]\n  compact [--apply]            deterministic compaction estimate / apply\n  version\n\nGlobal: --root <repo>",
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
        "setup" => cmd_setup(&root),
        "doctor" => cmd_doctor(&root),
        "compact" => (|| -> Result<(), Box<dyn std::error::Error>> {
            let store = Store::open(&root)?;
            if rest.iter().any(|a| a == "--apply") {
                let res = store.compact_apply()?;
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                let est = store.compact_estimate()?;
                println!("{}", serde_json::to_string_pretty(&est)?);
            }
            Ok(())
        })(),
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
