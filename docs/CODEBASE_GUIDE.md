# Codebase Guide

## Layout

```
Cargo.toml                  workspace: crates/core, crates/app
crates/core/src/
  model.rs                  Route, Event, KnowledgePath, RecallHit, Graph, Impact/Eval/Vault structs
  store.rs                  SQLite schema/pragmas/indexes, markdown frontmatter, events, secret scanner,
                            incremental rebuild, confidence lifecycle, vault export/import
  recall.rs                 tokenizer, similarity, score formula, budget packing, hybrid FTS5 + dense prefilter
  embedding.rs              deterministic hashed 128-dim embeddings + cosine + EMBED_MODEL_ID
  hash.rs                   SHA-256 hex helper (content hash + vault manifest)
  impact.rs                 local recall telemetry aggregation (savings, latency, daily p95, eval history)
  compact.rs                deterministic estimate/apply (clusters, stale drafts, paths)
crates/app/src/
  main.rs                   CLI commands (init, setup, doctor, serve, mcp, route, compact, eval,
                            impact, hook profiles, vault, proxy)
  server.rs                 axum HTTP API + /mcp + auth/CSP + static GUI + graph builder
  mcp.rs                    MCP JSON-RPC dispatch (stdio + HTTP) and tools (incl. suggest_routes)
  eval.rs                   eval harness 2.0 (ranking metrics, latency, gate, synthetic library)
  llm.rs                    optional high-IQ LLM compaction with validator
  proxy.rs                  pre-routing reverse proxy with in-process recall
  seed.rs                   10 sample routes for first-run demo
  startup.rs                optional start-on-login launcher (Windows Startup .vbs / XDG autostart)
web/                        React + Vite GUI (Board, Impact trend/eval history, Routes, Recall, Compact, Universe)
desktop/                    Tauri v2 desktop shell + NSIS installer script (excluded from cargo workspace)
  scripts/build-installer.ps1   web + engine + Tauri build -> desktop/installers/SmartToken_<ver>_x64-setup.exe
  src-tauri/icons/          complete platform icons (Windows/macOS/Linux/iOS/Android)
evals/golden.json           golden evaluation set (10 cases)
evals/baseline.json         stored golden baseline for `eval --gate`
assets/brand/icons/         complete brand icon sizes + multi-size icon.ico/icon.icns
scripts/generate_icons.py   regenerate brand/web icon sizes from 1024px source
starter/                    starter pack copied into new repos
docs/                       PRD, techstack, guide, Context7, glossary, ADR, threat model
.smarttoken/                this repo's own route memory (created by `smarttoken init`)
```

## Data flow

1. GUI/CLI/MCP call core `Store`.
2. `Store::open` applies idempotent pragmas/indexes and rebuilds only routes whose markdown SHA-256 or embedding model/dims changed (`route_vec.content_hash`/`embed_model`).
3. `Store::save_route` scans secrets, writes `routes/<id>.md`, upserts SQLite, FTS5 and vector rows.
4. `record_event` validates evidence for `verify`, appends `route_events`, updates status and decayed confidence, rewrites markdown.
5. `recall` loads batched `outcome_stats`, then for libraries >32 active routes prefilters with FTS5 BM25 + bounded dense candidates (fallback to exact full scan otherwise), reranks with similarity + score, packs within budget, and logs local telemetry (secret queries redacted).
6. `compact_apply` clusters verified routes, writes `paths/<id>.md`, archives duplicates with `merged_into`, logs archive events.
7. `vault export/import` exchanges markdown + JSON manifest with SHA-256 entries; import verifies all hashes, sizes, paths and secret scans before merging (skips existing ids unless `--overwrite`).
8. `doctor` opens SQLite read-only for integrity, routes/FTS/vector drift, size and prune hints; `eval` records run history into `eval_run` for the Impact tab.
9. `GET /api/v1/status` returns library counts plus `runtime` (`server`, `pid`, `started_at`, `uptime_seconds`, transports), `paused` and `autostart` for the header live badge and Guides runtime status panel. CLI commands are one-shot; long-running processes are `serve`, `proxy`, and `mcp` (stdio); the optional Tauri desktop shell is detected client-side via Tauri globals.
10. Runtime controls: `/api/v1/runtime/pause|resume` toggles `meta.runtime_paused` (hooks, proxy and MCP retrieval skip/fail-open while paused; manual CLI recall still works); `/runtime/stop` and `/runtime/quit` trigger graceful axum shutdown; `/runtime/autostart` enables/disables the login launcher (default off, removable). CLI equivalents: `smarttoken runtime ...` (HTTP client) and `smarttoken startup ...` (local launcher file).

## Add a route

- GUI: `+ route` or edit drawer.
- CLI: `smarttoken route add --sig "..." --task bugfix --stack node,express --verify "..."`.
- MCP: `save_route`.
- Manual: copy `.smarttoken/routes/_template.md`, fill frontmatter + body.

## Status lifecycle

`draft → testing → verified → stale → archived`

- `verify`/`verified`/`ok` → `verified` (evidence required).
- `fail`/`failed` → `verified` drops to `testing`.
- `testing` → draft becomes testing.
- `stale`, `archive`/`archived` set directly.
- `pin` sets `pinned = true` (score boost).
- Confidence (0.3-0.9) is deterministic from ok/fail counts and age decay with injectable clock.
- `route promote <id>` sets `verified` only when a non-empty verify/ok event exists.
- `route prune [--threshold] [--apply]` proposes/applies reversible archive (drafts) or stale (others).
- `route evolve` recomputes confidence and transitions: verified <0.45 → stale; testing ≥0.75 with verify evidence → verified.

## Hooks and eval

- Hook profiles: `SMARTTOKEN_HOOK_PROFILE=minimal|standard|strict`; `SMARTTOKEN_DISABLED_HOOKS` comma list; fail-open timeout `SMARTTOKEN_HOOK_TIMEOUT_MS`; `--dry-run`.
- Hooks: `session-start`, `session-end`, `pre-compact` (bounded context), `user-prompt` (opt-in advisory top 3).
- `smarttoken eval --file evals/golden.json [--gate evals/baseline.json] [--synthetic N]` reports precision@k, recall@k, MRR, pass@k, pass^k, p50/p95 latency, tokens, evidence loss.
- `smarttoken impact [--prune-days N]` exposes local recall telemetry, daily p95 trend, recent calls and eval history.

## Engine vs data

- Engine binary is global; project data lives in `<repo>/.smarttoken/`.
- Never copy the binary into a repo.
- `smarttoken.lock` pins engine version + schema version.
- Update engine once; project markdown and rules are untouched.

## Dev loop

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd web && npm ci && npm run build
cargo run -p smarttoken -- init --no-seed --root <tmp>
cargo run -p smarttoken -- doctor
```

Process per slice: spec → contract → test → implement → verify → review → audit → commit. Audit (deps/secrets/license) per milestone.
