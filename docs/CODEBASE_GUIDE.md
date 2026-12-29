# Codebase Guide

## Layout

```
Cargo.toml                  workspace: crates/core, crates/app
crates/core/src/
  model.rs                  Route, Event, KnowledgePath, RecallHit, Graph structs
  store.rs                  SQLite schema, markdown frontmatter parse/write, events, secret scanner
  recall.rs                 tokenizer, similarity, score formula, budget packing
  embedding.rs              deterministic hashed 128-dim embeddings + cosine
  compact.rs                deterministic estimate/apply (clusters, stale drafts, paths)
crates/app/src/
  main.rs                   CLI commands (init, setup, doctor, serve, mcp, route, compact, eval, hook, proxy)
  server.rs                 axum HTTP API + /mcp + auth/CSP + static GUI + graph builder
  mcp.rs                    MCP JSON-RPC dispatch (stdio + HTTP) and tools
  eval.rs                   golden-set evaluation harness
  llm.rs                    optional high-IQ LLM compaction with validator
  proxy.rs                  pre-routing reverse proxy with in-process recall
  seed.rs                   10 sample routes for first-run demo
web/                        React + Vite GUI (Board, Routes, Recall, Compact, Universe, token setting)
desktop/                    Optional Tauri v2 shell (excluded from cargo workspace)
evals/golden.json           golden evaluation set (10 cases)
starter/                    starter pack copied into new repos
docs/                       PRD, techstack, guide, Context7, glossary, ADR, threat model
.smarttoken/                this repo's own route memory (created by `smarttoken init`)
```

## Data flow

1. GUI/CLI/MCP call core `Store`.
2. `Store::save_route` scans secrets, writes `routes/<id>.md`, upserts SQLite + FTS5.
3. `record_event` validates evidence for `verify`, appends `route_events`, updates status, rewrites markdown.
4. `recall` filters routes, computes similarity + score, packs within budget.
5. `compact_apply` clusters verified routes, writes `paths/<id>.md`, archives duplicates with `merged_into`, logs archive events.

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
