# SmartToken — Product Requirements Document

## 1. Vision

Make coding agents get smarter the more you code, without training models: every verified solution becomes a **route** that is recalled, reused, scored by real outcomes, and compacted into efficient **knowledge paths**.

Tagline: *Route memory for coding agents.* Motto: *Verify, then remember.*

## 2. Problem

Agents and developers re-derive the same fixes, commands, and conventions across sessions and repositories. Existing tools either index code structure (what code is) or keep unstructured notes. Neither answers: *"which route has actually worked before, and how do I reuse it within my model's context budget?"*

## 3. Goals

1. Capture routes from real work with mandatory evidence before trust.
2. Recall relevant routes within a configurable token budget.
3. Improve ranking from outcomes (`route_events`), not from opinions.
4. Compact many routes into few knowledge paths, reversibly.
5. Work across agents (MCP), CLI, and a local GUI.
6. Zero-LLM default; no cloud required.

### Non-goals (MVP)

- Training or fine-tuning models.
- Autonomous background LLM calls.
- Multi-user or internet-facing deployment.
- Replacing code graphs (Graphify / CocoIndex) or task trackers.

## 4. Domain objects

| Object | Meaning |
| --- | --- |
| Route | Verified knowledge record: symptom, steps, `verify_cmd`, gotchas, evidence, persona, scope, status. |
| Knowledge Path | Compacted summary referencing canonical routes (`paths/*.md`). |
| Event | Outcome record (`verify`, `fail`, `testing`, `stale`, `archive`, `pin`). Never deleted. |
| Persona | Retrieval scope + answer contract (`coder`, `debugger`, `reviewer`, ...). Not a store. |
| Board | Kanban view over route statuses. Drag = write event. |
| Recall | Filter → similarity → score → pack within token budget. |
| Compact | User-triggered clustering/merge/archive into knowledge paths. |
| Rulepack | Versioned rules (`rules/`, personas, compaction). |

## 5. Functional requirements

- **F1 Capture** — GUI form, markdown import, MCP `save_route`, CLI. New routes are `draft`.
- **F2 Evidence gate** — `verify` requires non-empty evidence; otherwise rejected. Secrets rejected.
- **F3 Recall** — filters (persona, scope, status), hybrid FTS5 BM25 + bounded dense prefilter above 32 active routes (exact full-scan fallback otherwise), lexical + token similarity, batched outcome stats, score formula, progressive packing under `budget_tokens`, returns `tokens_used`.
- **F4 Scoring** — `score = similarity × (ok+1)/(ok+fail+2) × exp(-days_since_success/90)` with status multiplier and pin boost. Computed at query time.
- **F5 Board** — five columns; drag writes events; no content editing on board.
- **F6 Detail/edit** — markdown body, fields, event history, feedback actions.
- **F7 Compact** — deterministic estimate/apply: cluster verified routes by `task_type + stack`, canonical by outcomes, archive others with `merged_into`, create path. Stale drafts (>30 days) archived. Optional LLM compaction later, default off.
- **F8 Memory Universe** — graph of routes, paths, `similar_to`, `derived_from`, `merged_into`.
- **F9 Context meter** — recall and compact show token usage vs budget/model window.
- **F10 MCP** — stdio/HTTP tools: `suggest_routes` (max 3 metadata-only suggestions, re-verified in store), `recall_route`, `get_route`, `list_routes`, `save_route`, `report_outcome`, `compact_estimate`, `compact_apply`.
- **F11 Setup/doctor** — per-repo init, MCP client guide, non-overwriting hook installer with backups; read-only `doctor` reports integrity, routes/FTS/vector drift, DB size and telemetry prune hints.
- **F12 Eval harness** — `smarttoken eval` reports precision@k, recall@k, MRR, pass@k, pass^k, latency p50/p95, tokens, evidence loss; `--gate` exits non-zero on ranked-quality regression; `--synthetic N` benchmarks a generated library; runs are stored in `eval_run`.
- **F13 Hooks** — `session-start`, `session-end`, `pre-compact`, opt-in `user-prompt`; profiles `minimal|standard|strict`, `SMARTTOKEN_DISABLED_HOOKS`, fail-open timeout, dry-run.
- **F14 Lifecycle & confidence** — deterministic decayed confidence 0.3-0.9 with injectable clock; evidence-gated `route promote`, reversible `route prune`, `route evolve`.
- **F15 Portable vault** — `vault export/import` markdown+JSON bundle with SHA-256 manifest, secret/tamper/path/size checks, merge-only import (no hard delete).
- **F16 Impact telemetry** — local `recall_log` (prefilter/top route/cache fields), daily p95 trend, eval history, retention prune, estimate-labeled savings/speedup.

## 6. Personas (initial 10)

`planner`, `architect`, `coder`, `debugger`, `reviewer`, `tester`, `refactorer`, `migrator`, `ops`, `security`. Persona affects retrieval scope and answer format, never truth. Scores are tracked per persona via events.

## 7. Context flexibility

Per-model config: `context_window`, `reserve_output`, `safety_margin`. Effective recall budget default `min(10% window, 16k)`; overridable per call. Progressive disclosure: index/summary first, full detail via `get_route`. Must work for 8k, 128k, 200k, 1M windows.

## 8. Non-functional requirements

- Recall budget target: <50 ms for local store (fail-open in proxy mode later).
- Single binary, SQLite WAL, one writer queue.
- Markdown source of truth, human-readable, git-friendly; DB rebuildable.
- Engine global (`~/.smarttoken/bin`), data per repo (`.smarttoken/`).
- Deterministic behavior; no network calls by default.

## 9. Security & Threat Model (summary)

See [threat-model.md](security/threat-model.md).

- Local-only: bind `127.0.0.1`; bearer token for HTTP; MCP stdio local.
- Memory poisoning: evidence gate, validator, human approval, reversible archive.
- Prompt injection via route content: routes are data; rendered as text; no instruction execution.
- Secret leakage: scanner rejects secrets before save and in evidence.
- Path traversal / SQL injection: bounded data dir; prepared statements only.
- XSS: React escapes by default; no raw HTML rendering; strict CSP planned.
- Supply chain: lockfiles, `cargo audit`, `npm audit`, gitleaks in CI.
- License: MIT; no AGPL code copied.

Acceptance: tests for evidence gate, secret scanner, invalid event kinds, compact reversibility, recall budget.

## 10. Success metrics

Measured by `smarttoken eval` and `smarttoken impact`: recall precision@k/recall@k/MRR/pass@k/pass^k and p50/p95 latency on golden tasks, recall tokens used, local savings/latency telemetry, compaction compression ratio, zero evidence loss. Latency is machine-dependent and not gated; impact savings are local telemetry and read-time/speedup figures are labeled estimates.

## 11. Milestones

- **M0** Repo scaffold, docs, starter pack, CI. ✅
- **M1** Core Rust: schema, markdown store, recall, score, deterministic compact, tests. ✅ (lexical similarity)
- **M2** GUI: Board, Routes, Recall playground, Compact wizard, Memory Universe. ✅
- **M3** MCP stdio + multi-client setup. ✅
- **M4** Eval harness, hooks capture, HTTP MCP, auth token + CSP, optional LLM compaction. ✅
- **M5** Proxy pre-routing. ✅ (`smarttoken proxy`, fail-open, 50ms budget)
- **M6** `fastembed`/`sqlite-vec` embedding swap, Tauri shell (optional).
- **M7** ECC pattern adaptation (v0.2.0): incremental rebuild, batched stats, hybrid FTS5 recall, eval harness 2.0 + gate, telemetry trend/eval history, hook profiles, `suggest_routes`, read-only doctor, confidence lifecycle, portable vault. ✅
