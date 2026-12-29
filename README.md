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
- **MCP server** — stdio tools for OpenCode, Claude Code, Codex, Antigravity, Cursor, Gemini CLI and desktop clients.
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
smarttoken mcp                   # MCP stdio server
```

Use `--root <repo>` to target another repository.

## Architecture

```
Agent (OpenCode / Claude Code / Codex / desktop)
   │ MCP stdio / HTTP
   ▼
Rust core: axum + rusqlite + FTS5 + deterministic recall/score/compact
   ├─ routes/*.md + paths/*.md   source of truth (git-friendly)
   ├─ .smarttoken/data/*.db      events, scores, index (gitignored)
   └─ web/                       React + Vite GUI (Board, Recall, Compact, Universe)
```

- **Engine vs data** — engine binary is global; project data lives in `<repo>/.smarttoken/`.
- **Zero-LLM default** — retrieval, scoring, and compaction are deterministic. Optional high-IQ LLM compaction is user-triggered, never automatic.
- **Evidence before trust** — `verified` requires evidence; agent proposes, engine validates, human decides.

## Docs

- [PRD](docs/PRD.md)
- [Tech stack](docs/TECHSTACK.md)
- [Codebase guide](docs/CODEBASE_GUIDE.md)
- [Context7 rules](docs/CONTEXT7.md)
- [Glossary](docs/GLOSSARY.md)
- [Threat model](docs/security/threat-model.md)
- [Starter pack](starter/README.md)

## Status

`v0.1.0` — early MVP. Zero-LLM core is functional. Embedding-based similarity (`fastembed`), HTTP MCP transport, hooks capture, proxy pre-routing, and eval harness are planned next (see PRD milestones).

## License

MIT. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
