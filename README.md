![SmartToken — route memory for coding agents](assets/brand/og-banner.png)

# SmartToken

**Local route memory for coding agents.** The more you code, the smarter it gets — verified routes are remembered, reused, scored, and compacted into efficient knowledge paths.

SmartToken does not train models and does not call an LLM. It stores what actually worked (with evidence), ranks it by real outcomes, and serves it to any agent within the model's context budget.

## Features

- **Route memory** — markdown routes (`routes/*.md`) with evidence, `verify_cmd`, persona, stack, tool version, and lifecycle: `draft → testing → verified → stale → archived`.
- **Outcome scoring** — score computed at query time: `similarity × success_rate × freshness`, Bayesian-smoothed from real `route_events`.
- **Recall playground** — hybrid lexical + token similarity retrieval packed within a token budget (`tokens_used` vs `budget_tokens`).
- **Deterministic compaction** — merge verified duplicates into knowledge paths (`paths/*.md`), archive stale drafts. Reversible, no hard delete.
- **Kanban board** — drag cards between statuses; every move is an audited event. Verification requires non-empty evidence.
- **Memory Universe** — force-directed graph of routes, paths, similarity, and merge lineage.
- **MCP server** — stdio and HTTP (`POST /mcp`) tools for OpenCode, Claude Code, Codex, Antigravity, Cursor, Gemini CLI and desktop clients.
- **Hooks** — `hook session-start` injects recalled routes; `hook session-end` saves a draft from session payload.
- **Eval harness** — `smarttoken eval` measures recall pass rate, precision@k, token usage, evidence loss on a golden set.
- **Pre-routing proxy** — `smarttoken proxy --upstream URL` recalls in-process (50ms budget, fail-open) before forwarding.
- **Optional LLM compaction** — `compact --model ... --budget-tokens ...` user-triggered, validator-gated, dry-run by default.
- **Impact dashboard** — local recall telemetry charts: tokens saved vs full-library baseline, per-recall latency (p50/p95), estimate-labeled read-time saved, benchmark button, and `GET /api/v1/impact`.
- **Single binary** — Rust core + embedded HTTP API + local web GUI.

## Quickstart

Requirements: Rust (stable), Node 20+ for building the GUI.

```bash
cargo build --release
cargo run --release -p smarttoken -- init          # creates .smarttoken/, seeds 10 sample routes
cd web && npm install && npm run build && cd ..
cargo run --release -p smarttoken -- serve         # http://127.0.0.1:4317
```

Other commands:

```bash
smarttoken setup                 # write MCP client guide + AGENTS.md rule block
smarttoken doctor                # check install state
smarttoken route list
smarttoken route find "cors preflight" --budget 2000
smarttoken route feedback <id> verify --evidence "curl exit 0, HTTP 204"
smarttoken compact               # estimate (no LLM)
smarttoken compact --apply       # apply deterministic compaction
smarttoken eval                  # golden-set evaluation report
smarttoken hook session-start --task "cors preflight" --budget 2000
smarttoken hook session-end --file payload.json
smarttoken mcp                   # MCP stdio server
smarttoken proxy --port 4318 --upstream http://127.0.0.1:8080
```

Optional HTTP auth: set `SMARTTOKEN_TOKEN`; API and `/mcp` then require `Authorization: Bearer <token>`. In the GUI click `token` in the header to store it in `localStorage`.
Optional LLM compaction (off by default): `SMARTTOKEN_LLM_API_KEY=... smarttoken compact --model <m> --base-url <url> --budget-tokens 160000 [--apply]`.

Use `--root <repo>` to target another repository.

## Architecture

```
Agent (OpenCode / Claude Code / Codex / desktop)
   │ MCP stdio / HTTP
   ▼
Rust core: axum + rusqlite + FTS5 + deterministic recall/score/compact
   ├─ routes/*.md + paths/*.md   source of truth (git-friendly)
   ├─ .smarttoken/data/*.db      events, scores, index (gitignored)
   └─ web/                       React + Vite GUI (Board, Impact, Recall, Compact, Universe)
```

- **Engine vs data** — engine binary is global; project data lives in `<repo>/.smarttoken/`.
- **Zero-LLM default** — retrieval, scoring, and compaction are deterministic. Optional high-IQ LLM compaction is user-triggered, never automatic.
- **Evidence before trust** — `verified` requires evidence; agent proposes, engine validates, human decides.

## ACS coexistence

Works alongside [ACS (Agnostic Config Suites)](https://uikode.com/acs/) without migrating or touching ACS/9Router data:

```bash
smarttoken acs preflight    # read-only detection (ACS version, ports, target files)
smarttoken acs install      # merge-only MCP entries + rules block + backups + manifest
smarttoken acs status       # checks
smarttoken acs sync         # idempotent re-apply after `acs update`
smarttoken acs uninstall    # remove only SmartToken entries/markers
```

Details: [docs/integrations/acs.md](docs/integrations/acs.md), [ADR 0002](docs/adr/0002-acs-coexistence.md).

## Docs

- [PRD](docs/PRD.md)
- [Tech stack](docs/TECHSTACK.md)
- [Codebase guide](docs/CODEBASE_GUIDE.md)
- [Context7 rules](docs/CONTEXT7.md)
- [Glossary](docs/GLOSSARY.md)
- [Threat model](docs/security/threat-model.md)
- [Starter pack](starter/README.md)

## Status

`v0.1.0` — MVP complete. Zero-LLM core, GUI (with bearer-token support), MCP stdio + HTTP, hooks + setup snippets, eval harness, pre-routing proxy, optional LLM compaction (validated with mock provider test) are functional.

Similarity uses deterministic hashed embeddings + lexical overlap. `fastembed` was evaluated but its ONNX runtime has no prebuilt binary for this environment's `x86_64-pc-windows-gnullvm` toolchain; `embed_text()` in `crates/core/src/embedding.rs` is the single swap point for an ONNX/Model2Vec model later.

An optional Tauri v2 shell lives in `desktop/` (not required; the web GUI is fully functional).

## Brand assets

Logo, empty-state illustrations, and the social preview were generated with the NanoBanana image MCP (`nb/nanobanana-pro` / `nb/nanobanana-flash`). Sources and provenance: `assets/generated/`, `assets/brand/manifest.json`. Assets are static; there is no runtime image generation.

## License

MIT. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
