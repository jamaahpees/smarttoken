# Tech Stack

## Core engine (Rust)

| Need | Crate | Notes |
| --- | --- | --- |
| Async runtime | `tokio` | multi-thread, fs, net, io |
| HTTP API + static GUI | `axum` | on Tokio/Tower/Hyper |
| DB | `rusqlite` (bundled) | SQLite WAL, FTS5 |
| Serialize | `serde`, `serde_json` | |
| Time | `chrono` | RFC3339 timestamps |
| Vector search (planned) | `sqlite-vec` | vec0 KNN in same DB file |
| Embeddings (current) | deterministic hashed 128-dim vectors in `crates/core/src/embedding.rs` | zero deps; stored as BLOB in `route_vec`; `fastembed` swap planned |
| HTTP client | `ureq` | proxy forwarding + optional LLM compaction |
| MCP | minimal JSON-RPC in `crates/app/src/mcp.rs` | stdio + `POST /mcp`; wire-compatible with MCP 2024-11-05 |

## Data

- `routes/*.md`, `paths/*.md` — source of truth (git).
- `.smarttoken/data/smarttoken.db` — events, index, FTS5 (gitignored, persistent).
- `.smarttoken/cache/` — disposable.
- `~/.smarttoken/` — global engine + future global routes/personas/rulepacks.

## GUI

- React 19 + Vite 6, plain CSS (no UI framework yet).
- Kanban via native HTML5 drag-and-drop; Universe via custom SVG force layout.
- Served by the Rust binary from `web/dist`; dev mode proxies `/api` to `127.0.0.1:4317`.
- Tauri shell optional later; frontend reused.

## Optional / later

- LLM compaction: OpenAI-compatible provider chosen by user, on demand only.
- Local LLM (Ollama/LM Studio) for cheap curation, default off.
- CocoIndex Code MCP for code semantic search (offline, separate process).
- Graphify MCP for code graph overlay in Memory Universe.
- Hooks capture per client; HTTP MCP for desktop clients.

## Deliberately not used

- No Electron.
- No LLM call in hot path or background.
- No separate vector DB service.
- No AGPL code copied.
