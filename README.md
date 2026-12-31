![SmartToken — route memory for coding agents](assets/brand/og-banner.png)

# SmartToken

**Local route memory for coding agents.** The more you code, the smarter it gets — verified routes are remembered, reused, scored, and compacted into efficient knowledge paths.

SmartToken does not train models and does not call an LLM. It stores what actually worked (with evidence), ranks it by real outcomes, and serves it to any agent within the model's context budget.

## Features

- **Route memory** — markdown routes (`routes/*.md`) with evidence, `verify_cmd`, persona, stack, tool version, and lifecycle: `draft → testing → verified → stale → archived`.
- **Outcome scoring** — score computed at query time: `similarity × success_rate × freshness`, Bayesian-smoothed from real `route_events` (batched aggregate query, no per-candidate N+1).
- **Recall playground** — hybrid lexical + token similarity retrieval packed within a token budget (`tokens_used` vs `budget_tokens`). Above 32 active routes, FTS5 BM25 plus bounded dense candidates prefilter before reranking; small libraries use the exact full scan.
- **Incremental index** — `Store::open` re-embeds only routes whose markdown content hash or embedding model/dimensions changed; SQLite WAL pragmas and filter indexes are applied idempotently.
- **Deterministic compaction** — merge verified duplicates into knowledge paths (`paths/*.md`), archive stale drafts. Reversible, no hard delete.
- **Route confidence and lifecycle** — deterministic decayed confidence in 0.3-0.9 from verify/fail events and age; `route promote` is evidence-gated, `route prune` proposes reversible archive/stale cleanup, `route evolve` recomputes confidence and transitions.
- **Portable vault** — `vault export` writes a markdown+JSON bundle with a SHA-256 manifest; `vault import` verifies hashes, rejects secrets/tampering/unsafe paths, enforces size bounds, and merges without deleting existing routes.
- **Kanban board** — drag cards between statuses; every move is an audited event. Verification requires non-empty evidence.
- **Memory Universe** — live galaxy/planetary graph of routes, paths, similarity, and merge lineage: concentric orbit rings by status, gradient planet nodes with halos/moons/rings, glowing memory core, twinkling starfield, curved glowing edges, pan/zoom and 2-hop focus (reduced-motion safe).
- **MCP server** — stdio and HTTP (`POST /mcp`) tools for OpenCode, Claude Code, Codex, Antigravity, Cursor, Gemini CLI and desktop clients, including metadata-only `suggest_routes` (max 3, re-verified against the store).
- **Hooks** — `hook session-start` injects recalled routes; `hook session-end` saves a draft from session payload; `hook pre-compact` emits bounded carry-over context; opt-in `hook user-prompt` emits up to 3 advisory suggestions. Profiles (`SMARTTOKEN_HOOK_PROFILE=minimal|standard|strict`), `SMARTTOKEN_DISABLED_HOOKS`, fail-open timeout (`SMARTTOKEN_HOOK_TIMEOUT_MS`), and `--dry-run` are supported.
- **Eval harness** — `smarttoken eval` reports precision@k, recall@k, MRR, pass@k, pass^k, latency p50/p95, tokens, and evidence loss; `--gate <baseline.json>` exits non-zero on ranked-quality regression; `--synthetic N` benchmarks a generated library.
- **Doctor diagnostics** — read-only `smarttoken doctor` reports SQLite integrity, routes/FTS/vector drift, DB size, and telemetry prune hints.
- **Pre-routing proxy** — `smarttoken proxy --upstream URL` recalls in-process (50ms budget, fail-open) before forwarding.
- **Optional LLM compaction** — `compact --model ... --budget-tokens ...` user-triggered, validator-gated, dry-run by default.
- **Impact dashboard** — local recall telemetry charts: tokens saved vs full-library baseline, per-recall latency (p50/p95), daily p95 trend, eval-run history, estimate-labeled read-time saved, benchmark button, and `GET /api/v1/impact`.
- **Guides & Documentation tab** — in-app technical integration guides (MCP, hooks/profiles, CLI, vault, coexistence), an interactive workflow visualizer for the coding loop, hook lifecycle, eval/impact loop, and portable vault safety flow, plus a runtime status panel (API server live/pid/uptime, web vs Tauri desktop shell, CLI process checks).
- **Runtime status & controls** — header `API live/paused/offline` badge with 15s heartbeat; `GET /api/v1/status` includes `runtime.server`, `pid`, `started_at`, `uptime_seconds`, transport list, `paused` and `autostart`. Guides tab can Pause/Resume automation (hooks/proxy/MCP retrieval skip while paused; manual CLI recall still works), Stop server, Quit app, and Enable/Disable start-on-login (default off; Windows Startup `.vbs` hidden launcher, removable). CLI: `smarttoken runtime status|pause|resume|stop|quit`, `smarttoken startup status|enable|disable`.
- **Global OpenCode enforcer** — `integrations/opencode/smarttoken-enforcer/` plugin. When SmartToken is ON (API reachable and not paused), every user prompt triggers a local recall and injects an enforcement context requiring SmartToken MCP tools and evidence-backed `report_outcome`; when OFF/paused/unreachable it is a silent fail-open no-op. Install: copy to `~/.config/opencode/plugins/smarttoken/index.js` and add `"./plugins/smarttoken"` to the OpenCode `plugin` list. Because OpenCode CLI, TUI and Desktop share the same server/plugin host, the plugin applies to all of them.
- **Global CLI enforcement** — hooks support `--stdin` hook payloads (Claude/Antigravity/Codex JSON), `--profile`, and `--enforce`. Global installs are merge-only with backups: Claude Code `~/.claude/settings.json` hooks (SessionStart, UserPromptSubmit, PreCompact) + `~/.claude.json` MCP; Codex `~/.codex/config.toml` MCP + `~/.codex/AGENTS.md`; global `GEMINI.md`/`CLAUDE.md` rule blocks; Antigravity and Hermes MCP via `smarttoken acs install`. SmartToken desktop app bundles the engine and spawns it hidden on `127.0.0.1:4317`, so its UI is always served by the same live app.
- **Single binary** — Rust core + embedded HTTP API + local web GUI.
- **Desktop app installer (v0.2.0)** — Tauri v2 shell in `desktop/` with a versioned NSIS installer (`desktop/installers/SmartToken_0.2.0_x64-setup.exe`) that bundles the engine as a hidden sidecar, starts it on `127.0.0.1:4317` (or reuses a running server), stops it on quit, and ships a complete icon set.
- **Complete icon assets** — full platform icon set (`desktop/src-tauri/icons/`: Windows `.ico` + Store logos, macOS `.icns`, Linux PNGs, iOS AppIcon, Android mipmaps) and brand/web sizes (`assets/brand/icons/`, `web/public/favicon*`), reproducible with `scripts/generate_icons.py` and `npx tauri icon`.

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
smarttoken doctor                # read-only integrity, drift, size, prune hints
smarttoken route list
smarttoken route find "cors preflight" --budget 2000
smarttoken route feedback <id> verify --evidence "curl exit 0, HTTP 204"
smarttoken route promote <id>    # evidence-gated promotion to verified
smarttoken route prune --threshold 0.35 [--apply]
smarttoken route evolve          # recompute confidence + lifecycle transitions
smarttoken compact               # estimate (no LLM)
smarttoken compact --apply       # apply deterministic compaction
smarttoken eval                  # golden-set evaluation report
smarttoken eval --gate evals/baseline.json   # regression gate (non-zero on drop)
smarttoken eval --synthetic 1000 # synthetic library benchmark
smarttoken vault export ./vault  # portable markdown+JSON bundle with SHA-256 manifest
smarttoken vault import ./vault  # verify hashes/secrets then merge (no deletes)
smarttoken impact [--prune-days 30]
smarttoken runtime status|pause|resume|stop|quit   # control running server
smarttoken startup status|enable|disable           # auto-start on login (default off)
smarttoken hook session-start --task "cors preflight" --budget 2000
smarttoken hook session-end --file payload.json
smarttoken hook pre-compact --task "cors preflight" --budget 2000
smarttoken hook user-prompt --prompt "cors preflight"   # strict profile only
smarttoken mcp                   # MCP stdio server
smarttoken proxy --port 4318 --upstream http://127.0.0.1:8080
```

Hooks are fail-open and configurable: `SMARTTOKEN_HOOK_PROFILE=minimal|standard|strict`, `SMARTTOKEN_DISABLED_HOOKS=user-prompt,pre-compact`, `SMARTTOKEN_HOOK_TIMEOUT_MS=2000`; add `--dry-run` to print the planned action without touching the store. `smarttoken setup --hooks` merges into `.claude/settings.json` with a backup and never overwrites existing user hooks or MCP entries.

Impact numbers come from local `recall_log` telemetry. The one-click benchmark measures synthetic recall calls against your active routes, not real agent traffic; read-time/speedup figures are labeled estimates (assuming 1,000 tokens/s prefill). The golden eval baseline in `evals/baseline.json` was measured on the seeded 10-route library; latency values are machine-dependent and not gated.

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

`v0.2.0` — zero-LLM core with batched scoring, incremental content-hash rebuild, hybrid FTS5+dense recall, eval harness 2.0 with regression gate, telemetry trend/eval history, profile-aware hooks, `suggest_routes` MCP, read-only doctor diagnostics, confidence lifecycle, and SHA-256 portable vault. GUI (with bearer-token support), MCP stdio + HTTP, pre-routing proxy, and optional LLM compaction (validated with mock provider test) remain functional.

Similarity uses deterministic hashed embeddings + lexical overlap. `fastembed` was evaluated but its ONNX runtime has no prebuilt binary for this environment's `x86_64-pc-windows-gnullvm` toolchain; `embed_text()` in `crates/core/src/embedding.rs` is the single swap point for an ONNX/Model2Vec model later.

Optional Tauri v2 shell lives in `desktop/` (the web GUI is fully functional without it). Build a versioned Windows installer with `cd desktop && npm install && npm run build:installer`; output goes to `desktop/installers/SmartToken_<version>_x64-setup.exe` and the shell spawns/stops the bundled engine automatically (see `desktop/README.md`).

## Brand assets

Logo, empty-state illustrations, and the social preview were generated with the NanoBanana image MCP (`nb/nanobanana-pro` / `nb/nanobanana-flash`). Sources and provenance: `assets/generated/`, `assets/brand/manifest.json`. Assets are static; there is no runtime image generation.

Complete app icon sets are derived from the 1024px source: `assets/brand/icons/` (PNG 16-1024 + multi-size `.ico` + `.icns`), `web/public/favicon*` + `apple-touch-icon.png`, and `desktop/src-tauri/icons/` (Windows `.ico`/Store logos, macOS `.icns`, Linux PNG, iOS AppIcon, Android mipmaps). Regenerate brand/web sizes with `python scripts/generate_icons.py` and platform icons with `cd desktop && npx tauri icon ../assets/generated/smarttoken_app-icon_20261230-140342_01.png`.

## License

MIT. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
