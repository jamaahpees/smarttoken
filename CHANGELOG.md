# Changelog

All notable changes to this project are documented here. Format based on Keep a Changelog; versioning follows SemVer.

## [0.2.0] - 2026-12-30

### Added

- Eval harness 2.0: `mean_precision_at_k`, `mean_recall_at_k`, `mrr`, `pass_at_k`, `pass_pow_k` (pass^k with 3 assumed trials), measured `latency_avg_ms`/`latency_p50_ms`/`latency_p95_ms`, per-case recall/reciprocal-rank/latency fields, `--gate <baseline.json>` regression gate with non-zero exit code, `--synthetic N` deterministic library benchmark, and `evals/baseline.json` measured on the seeded 10-route golden set (precision@k 0.7833, recall@k 1.0, MRR 1.0, pass@k/pass^k 1.0).
- Telemetry and Impact: nullable `recall_log` fields (`prefilter_candidates`, `top_route`, `cache_hit`), `eval_run` history table, daily p95 latency trend, eval history table in the Impact tab, `smarttoken impact [--prune-days N]`, and retention pruning (`prune_recall_log`, `prune_eval_runs`, `prune_telemetry`).
- Hook lifecycle: `hook pre-compact` (bounded carry-over context), opt-in `hook user-prompt` (up to 3 advisory suggestions), `SMARTTOKEN_HOOK_PROFILE=minimal|standard|strict`, `SMARTTOKEN_DISABLED_HOOKS`, fail-open timeout `SMARTTOKEN_HOOK_TIMEOUT_MS`, `--dry-run`, generated hook scripts/README, and installer tests proving existing hooks/MCP entries are preserved with backups.
- MCP tool `suggest_routes` (max 3 metadata-only suggestions: `id`, `problem_sig`, `status`, `tokens_estimated`), re-verified against the store so missing/archived routes are dropped.
- Read-only `doctor` diagnostics: SQLite `integrity_check`, routes/FTS/vector drift counts with bounded sample, DB size, and telemetry prune hints (at most 12 output lines; DB bytes unchanged by diagnostics).
- Route confidence lifecycle: deterministic decayed confidence in 0.3-0.9 with injectable clock (`compute_confidence`), evidence-gated `route promote`, reversible `route prune [--threshold] [--apply]`, `route evolve` transitions, confidence persisted in route markdown/DB and shown in route detail.
- Portable vault: `vault export <dir> [--status] [--scope]` writes markdown+JSON bundle with SHA-256 manifest (format/version/size/count bounds), `vault import <dir> [--overwrite]` verifies hashes/sizes/secrets/paths before any write, skips existing ids by default, and never deletes.
- Core performance (Phase 01): idempotent SQLite pragmas (`synchronous=NORMAL`, `busy_timeout=5000`, `temp_store=MEMORY`, `cache_size`, `mmap_size`), indexes on route events/status/updated/recall log, batched `outcome_stats()` replacing per-candidate N+1 queries, incremental content-hash + embedding-model `rebuild_from_disk`, and hybrid FTS5 BM25 + bounded dense candidate prefilter with full-scan fallback for small libraries/empty tokens.
- Provenance: ECC (MIT) patterns documented in `NOTICE`.
- Web Guides tab: "Guides & Documentation" with an interactive workflow visualizer (coding loop, hook lifecycle, eval/impact, vault/safety), technical integration cards (MCP config, autonomous agent contract, hook profiles, CLI/vault/coexistence), copyable snippets, and guardrails summary.
- Runtime status: `/api/v1/status` reports server `pid`, `started_at`, `uptime_seconds` and transports; header shows `API live/offline` (15s heartbeat) plus desktop-shell detection; Guides tab shows API server, Interface (web/Tauri desktop), and CLI/process-check cards.
- Memory Universe visual refresh: galaxy/planetary layout with radial orbit rings per status (inspired by Context7 d3-force radial/collision/link guidance, implemented dependency-free in SVG), gradient planet nodes with halos, knowledge-path rings, pin rings, usage moons, glowing memory core, deterministic twinkling starfield, curved flow edges, edge-aware label clamping, and reduced-motion-safe orbit/twinkle/pulse animations.
- Runtime controls & startup manager: Guides Runtime status adds Pause/Resume automation (`runtime_paused` meta flag; hooks, proxy and MCP retrieval return empty/fail-open while paused; manual CLI recall still works), Stop server (`POST /api/v1/runtime/stop` graceful shutdown), Quit (`/runtime/quit` + desktop `quit_app` command), and Enable/Disable start-on-login (`POST /api/v1/runtime/autostart`, default off; Windows Startup hidden `.vbs` launcher removable by disable). CLI `smarttoken runtime status|pause|resume|stop|quit` and `smarttoken startup status|enable|disable`; header chip shows `API paused` when paused.

### Changed

- Workspace version bumped to 0.2.0.
- `Route` carries persisted `confidence` (default 0.5 for older routes); `route_events` record updates refresh confidence deterministically.
- `setup` hooks snippet includes `PreCompact`; generated hook docs describe profiles, disabled list, timeout, and dry-run.

### Notes

- Benchmark/impact savings figures are local telemetry; the one-click benchmark runs synthetic recall calls, not real agent traffic. Read-time/speedup values remain labeled estimates (1,000 tokens/s assumption). Eval latency is machine-dependent and not part of the regression gate.
- No ACS/9Router data is written; no hard delete was added (archive/stale only).

## [0.1.0] - 2026-12-29

### Added

- Rust workspace: `smarttoken-core` (store, recall, score, deterministic compact) and `smarttoken` binary (CLI, HTTP API, MCP stdio).
- Markdown routes (`routes/*.md`) with frontmatter, evidence-gated `verify`, event history, secret scanner.
- Recall with token budget packing and `tokens_used` reporting.
- Deterministic compaction: verified clusters → knowledge paths, stale draft archive, reversible.
- Local web GUI: Board, Routes, Recall playground, Compact wizard, Memory Universe graph.
- MCP stdio tools: `recall_route`, `get_route`, `list_routes`, `save_route`, `report_outcome`, `compact_estimate`, `compact_apply`.
- Starter pack, docs (PRD, techstack, codebase guide, Context7, glossary, threat model, ADR).
- CI workflows, issue/PR templates, dependabot, security policy, MIT license.
- Deterministic hashed local embeddings (128-dim) fused with lexical similarity.
- HTTP MCP endpoint (`POST /mcp`), optional bearer token (`SMARTTOKEN_TOKEN`), CSP header.
- Hooks: `hook session-start` (recall injection) and `hook session-end` (draft save).
- Eval harness (`smarttoken eval`) + `evals/golden.json` (10 cases, pass rate 1.0 on seed).
- Pre-routing proxy (`smarttoken proxy`) with in-process recall, timeout, fail-open, `x-smarttoken-routes` header.
- Optional LLM compaction (`compact --model ...`) with validator, budget, dry-run default.
- `setup` writes MCP client config snippets under `.smarttoken/clients/` and lifecycle hook scripts/snippets under `.smarttoken/clients/hooks/`.
- GUI token setting (localStorage → `Authorization: Bearer`).
- Mock-provider unit test for optional LLM compaction (validator + apply + archive event).
- Optional Tauri v2 desktop shell scaffold under `desktop/`.
- `embed_text()` swap point documented; fastembed/ONNX blocked on `x86_64-pc-windows-gnullvm` prebuilt availability.
- ACS (Agnostic Config Suites) coexistence: `smarttoken acs preflight|install|sync|status|verify|uninstall` — merge-only config, backups, manifest with ACS/adapter version, idempotent sync after ACS updates, clean uninstall. Docs + ADR 0002.
- Memory Universe: path detail panel (fixes path-node click), node search, status filter, edge-kind filter, time-window slider, zoom/pan, 2-hop focus on double-click, node timestamps in graph API.
- Project-local Claude hooks via `smarttoken setup --hooks` (`.claude/settings.json`, merge + backup).
- Static file handler rejects traversal paths; test added.
- Dependabot ignores semver-major for npm and GitHub Actions (stability).
- Brand assets generated with NanoBanana MCP: app logo/favicon, Tauri icon set (32/128/128@2x/ico), Board and Memory Universe empty states, OG banner; provenance manifest in `assets/brand/manifest.json`.
- GUI refresh: token-based dark design system, accessible evidence/token dialogs and route drawer, keyboard-safe board, refreshed Recall/Compact/Routes/Universe layouts, new NanoBanana empty states and universe backdrop.
- Impact dashboard: local `recall_log` telemetry written by `Store::recall` (secret-containing queries redacted), `Store::impact()` + `GET /api/v1/impact`, Impact tab with KPI cards, per-recall used-vs-saved bars, measured latency chart, estimate-labeled read-time/speedup (assumes 1,000 tokens/s prefill; baseline = full active library), recent-recall table, and one-click benchmark over active routes.
