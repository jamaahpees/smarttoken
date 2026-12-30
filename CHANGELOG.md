# Changelog

All notable changes to this project are documented here. Format based on Keep a Changelog; versioning follows SemVer.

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
