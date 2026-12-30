# SmartToken ECC Adaptation - Master PRD

**Target Repository:** `D:\coding\SmartToken`
**Technology Stack:** Rust 1.98 (rusqlite/SQLite WAL + FTS5, axum, serde), React 19 + Vite 8, vanilla CSS with design tokens, Windows PowerShell toolchain
**Author:** Anke van der Meer (Lead Orchestrator) & Zaki de Vries (Executor)
**Authoring Agent:** acs
**Current Version:** `0.1.0`
**Target Release Version:** `0.2.0` (Minor - retrieval performance, eval harness, lifecycle hooks, route confidence and portable vault)
**Status:** IN PROGRESS (0/4 PHASES COMPLETED)
**Relevance:** RELEVANT
**Confidence Score:** 97%
**Target Delivery:** Multi-Phase Modular Architecture
**Created:** 2026-12-30 12:00 (UTC+7)
**Completed Date:** TBD
**Duration:** TBD
**Last Updated:** 2026-12-30 12:00 (UTC+7)
**Verification Verdict:** PENDING
**Next Milestone:** Phase 01 - Core storage and retrieval performance
**Primary Keywords:** SQLite WAL, FTS5 BM25, hybrid retrieval, recall latency, incremental rebuild, eval pass^k, hooks, route confidence, zero-LLM

## 1. Structured Metadata Header

Branch: `feat/ecc-adaptation` (stacked on `feat/gui-impact-charts`, PR #10).
Source patterns: ECC (MIT) — `context-retrieval.js`, `context-routing-index.js`, `eval-harness`, `continuous-learning-v2`, `unified-memory`, `content-hash-cache-pattern`, `cost-tracking`, `hooks/run-with-flags.js`, `ecc2/src/harness_eval.rs`.
Constraints: zero-LLM default, local-only, no secrets in routes/logs, no writes to ACS/9Router data, no hard delete, MIT-compatible reimplementation (no wholesale code copy), no direct push to protected `main`.

## 2. Executive Summary & Strategic Vision

**Context & Core Pain Points:** `Store::open()` currently re-reads and re-embeds every route markdown file on every CLI/MCP/server/hook start. `Store::recall()` loads all routes and vectors and executes three SQL queries per candidate (`outcome_counts` x2 + `last_success_at`), while the existing `routes_fts` FTS5 table is populated but never queried. Evaluation covers only precision@k and tokens, hooks are limited to session-start/session-end, route lifecycle lacks time-decayed confidence, and there is no portable export/import bundle or lightweight MCP suggestion tool.

**Architectural Vision:** Keep SmartToken a small, zero-LLM local route-memory app while adapting ECC's proven operational patterns: incremental content-hash rebuild, batched SQLite scoring with pragmas and indexes, hybrid FTS5 + dense retrieval with safe fallback, pass@k/pass^k eval gates, ranking/impact telemetry, profile-aware lifecycle hooks, evidence-gated route confidence, SHA-256 portable vaults, and a lightweight `suggest_routes` MCP tool. End state: recall latency stays low at 1k+ routes with no golden-eval regression, and real usage telemetry measures the improvement.

## 3. Visual & Interface Design: Before vs After

**CLI / Backend / Engine (ASCII evolution):**

Before:
```
$ smarttoken route find "sqlite database is locked"
[open] read 10 md -> re-embed 10 routes -> rewrite fts
[recall] list all routes + all vec -> 3 SQL/candidate
```

After:
```
$ smarttoken route find "sqlite database is locked"
[open] 0 changed (content hash + embed model match)
[recall] fts5 prefilter -> batched outcome stats -> rerank
[impact] telemetry includes prefilter candidates + p95 trend
```

**Frontend / GUI / Web:** Impact tab gains p95 latency trend and eval-run history using existing 8pt grid, W3C design tokens, accessible tables/SVG, focus-visible states, reduced-motion respected, and labeled ESTIMATE values. No new chart library.

## 4. Parallel Multi-Agent Execution Waves (DAG Matrix)

- **Wave 1 (Contract-First / Core):** Phase 01 freezes schema additions and Store APIs, then implements A+B+C sequentially because `store.rs`/`recall.rs` are shared exclusive locks.
- **Wave 2 (Measurement + Telemetry):** Phase 02 implements eval harness and Impact telemetry/UI. `D` (in-process cache) is conditional: only implement if post-Phase-01 benchmark shows DB load dominating; otherwise record measured justification for deferral.
- **Wave 3 (Agent Workflow):** Phase 03 implements profile-aware hooks, `suggest_routes` MCP tool and bounded diagnostics.
- **Wave 4 (Learning & Memory):** Phase 04 implements route confidence/lifecycle, portable vault export/import, and docs/release notes.
- **Final Gate:** independent reviewer + verifier + auditor run read-only after implementation waves.

Air-gap rule: each phase's implementer owns its files exclusively; verification agents are read-only; no two implementing subagents edit the same checkout concurrently.

## 5. Sub-Phase Breakdown Table (Air-Gapped Boundaries)

| Phase | Title | File Plan | Target File Boundaries (Air-Gapped) | Parallel Wave | Status |
|---|---|---|---|---|---|
| **Phase 01** | Core storage & retrieval performance | `phase-01-core-performance.md` | `crates/core/src/store.rs`, `crates/core/src/recall.rs`, `crates/core/src/embedding.rs`, `crates/core/src/lib.rs`, `crates/core/src/compact.rs`, `crates/core/src/model.rs`, `crates/core/src/impact.rs`, `crates/core/tests/store_flow.rs`, `crates/core/tests/recall_hybrid.rs`, `Cargo.toml`, `Cargo.lock`, `crates/app/src/server.rs`, `crates/app/src/main.rs`, `evals/golden.json` | Wave 1 | IN PROGRESS |
| **Phase 02** | Eval harness, telemetry & Impact UI | `phase-02-eval-telemetry.md` | `crates/app/src/eval.rs`, `crates/app/src/main.rs`, `crates/core/src/impact.rs`, `crates/core/src/model.rs`, `crates/core/src/store.rs`, `crates/core/tests/store_flow.rs`, `crates/app/src/server.rs`, `web/src/App.jsx`, `web/src/styles.css` | Wave 2 | PENDING |
| **Phase 03** | Hook profiles, `suggest_routes`, doctor | `phase-03-agent-workflow.md` | `crates/app/src/main.rs`, `crates/app/src/mcp.rs`, `crates/app/src/server.rs` | Wave 3 | PENDING |
| **Phase 04** | Route confidence, portable vault, docs | `phase-04-learning-memory.md` | `crates/core/src/store.rs`, `crates/core/src/recall.rs`, `crates/core/src/impact.rs`, `crates/core/src/model.rs`, `crates/core/src/embedding.rs`, `crates/core/tests/store_flow.rs`, `crates/app/src/main.rs`, `crates/app/src/server.rs`, `web/src/App.jsx`, `README.md`, `CHANGELOG.md` | Wave 4 | PENDING |
| **Final Gate** | Verification, review, audit | verification checklist | read-only across repo; docs updates in `README.md`, `CHANGELOG.md` | Final Gate | PENDING |

## 6. Measurable KPIs & Success Criteria

| Dimension | Target Parameter | Baseline (Before) | Success Target (After) | Verification Method |
|---|---|---|---|---|
| **Recall latency** | `recall_log` avg/p95 at 10 routes and generated 1k route library | 10 routes: avg 2.35 ms, p95 4.60 ms (benchmark-only telemetry) | No regression at 10 routes; measured p95 improvement at 1k routes vs pre-change A/B benchmark; exact target fixed after baseline capture | Benchmark command + `cargo test --workspace`; report measured numbers only |
| **Golden retrieval quality** | `evals/golden.json` precision@k & pass rate | Current eval baseline (capture before Phase 01) | Precision@k and pass rate do not regress; new recall@k/MRR recorded | `smarttoken eval` JSON output before/after |
| **Open/startup cost** | Routes upserted on second `Store::open` | All routes re-upserted every open | 0 upserts when files unchanged; N only for changed files | Integration tests counting changed rows |
| **Eval rigor** | pass^k regression + latency metrics available | Only precision@k and tokens | Eval report includes precision@k, recall@k, MRR, pass@k/pass^k, p50/p95; non-zero exit on regression threshold | Unit/integration tests + CLI eval with JSON |
| **Token efficiency** | `tokens_used` per recall and `suggest_routes` payload | Recall tokens baseline from eval | No increase in tokens for same/better quality; suggest_routes returns <=3 summaries with bounded description | Eval report + MCP tool test |
| **Security / coexistence** | Secret scan and redaction tests | Passing | All existing + new tests pass; 0 secrets in logs/routes; no ACS/9Router writes | `cargo test --workspace`; review diff |
| **Verification cleanliness** | fmt/clippy/test/web build | Passing at d4b81cf | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cd web && npm run build` all exit 0 | Command output captured in final report |

### 6.1 Formal Traceability Matrix

| Requirement ID (Sec 2) | Architecture Anchor (Sec 4) | Micro-Chunk ID (Sec 5) | Target File(s) | Test Assertion / Deterministic Verification (Sec 7) |
|---|---|---|---|---|
| REQ-01 Batched stats + pragmas/indexes | Wave 1 / Phase 01 A | Chunk 1.1 | `crates/core/src/store.rs`, `recall.rs` | `recall_uses_batched_outcome_stats`; all store tests pass; golden eval no regression |
| REQ-02 Incremental rebuild hash/model | Wave 1 / Phase 01 B | Chunk 1.2 | `store.rs`, `embedding.rs`, `Cargo.toml` | `second_open_without_changes_skips_upsert`; one-file edit reloads one route; model change reloads |
| REQ-03 Hybrid FTS5 retrieval | Wave 1 / Phase 01 C | Chunk 1.3 | `store.rs`, `recall.rs`, tests | `fts_special_characters_do_not_error`; filters/budget/ranking retained; golden eval no regression |
| REQ-04 Eval harness 2.0 | Wave 2 / Phase 02 E | Chunk 2.1 | `crates/app/src/eval.rs`, `main.rs`, tests | Eval JSON has precision@k, recall@k, MRR, pass@k/pass^k, p50/p95; regression gate exit code |
| REQ-05 Telemetry & Impact UI | Wave 2 / Phase 02 F | Chunk 2.2 | `impact.rs`, `model.rs`, `server.rs`, web | Impact test asserts new fields render/API; web build succeeds; no secret query leak |
| REQ-06 Hook profiles & lifecycle | Wave 3 / Phase 03 G | Chunk 3.1 | `crates/app/src/main.rs` | Hook dry-run/profile/disabled/timeout tests; pre-compact and user-prompt outputs bounded |
| REQ-07 MCP `suggest_routes` | Wave 3 / Phase 03 J | Chunk 3.2 | `crates/app/src/mcp.rs` | MCP test returns <=3 compact summaries and re-verifies stored route |
| REQ-08 Bounded doctor diagnostics | Wave 3 / Phase 03 K | Chunk 3.3 | `crates/app/src/main.rs` | Doctor reports integrity/drift/db size; read-only and bounded output |
| REQ-09 Route confidence & lifecycle | Wave 4 / Phase 04 H | Chunk 4.1 | `store.rs`, `recall.rs`, `model.rs`, `main.rs` | No verified without evidence; deterministic decay; promote/prune tests |
| REQ-10 Portable vault + docs | Wave 4 / Phase 04 I | Chunk 4.2 | `store.rs`, `main.rs`, `README.md`, `CHANGELOG.md` | Export/import round-trip verifies SHA-256 manifest; secret on import rejected; README/CHANGELOG updated |

## 7. Concrete End-to-End Test Scenarios

### Scenario 1: Recall stays fast and correct after incremental open
1. **Given**: A repository with seeded routes and a warmed `.smarttoken/data/smarttoken.db`; files unchanged since last open.
2. **When**: `Store::open` runs, then `Store::recall("cors preflight express")` executes.
3. **Then**:
   - `rebuild_from_disk` upserts 0 routes and does not rewrite vectors/FTS.
   - Recall returns expected verified route(s) within budget and stores one `recall_log` row; `candidates` count reflects prefilter path.
   - All special-character queries (`"`, `-`, `OR`, `()`) succeed without SQL error.

### Scenario 2: Eval regression gate blocks quality drop
1. **Given**: A stored eval baseline JSON for `evals/golden.json`.
2. **When**: `smarttoken eval --gate <baseline>` runs after a retrieval change.
3. **Then**:
   - JSON includes precision@k, recall@k, MRR, pass@k/pass^k, p50/p95 latency.
   - Exit code 0 when metrics meet baseline; non-zero with clear field diff when precision or pass^k drops.
   - Scope filter and secret redaction still apply.

### Scenario 3: Hook lifecycle and MCP suggestions stay bounded
1. **Given**: SmartToken server/MCP and a project with hooks configured in `standard` profile.
2. **When**: `hook pre-compact`, `hook user-prompt` (advisory) and MCP `suggest_routes` run.
3. **Then**:
   - Output respects configured budget and returns at most 3 compact suggestions for `suggest_routes`.
   - Disabled hook/profile/dry-run settings are honored; hook timeout fails open without breaking the agent session.
   - No existing MCP entries or ACS/9Router data are overwritten.

### Scenario 4: Evidence-gated lifecycle and portable vault
1. **Given**: A draft route and a bundle exported from it.
2. **When**: Promote is attempted without evidence; then evidence is recorded; then bundle is imported into a fresh repo.
3. **Then**:
   - Promotion without evidence is rejected; promotion with valid evidence succeeds; confidence changes deterministically with time-decay.
   - Import verifies SHA-256 manifest, rejects secrets/tampered files, and round-trips routes without hard-deleting existing data.
   - `doctor` reports DB integrity/drift with bounded read-only output.

## 8. Artifact Contract & Verification Matrix

| Wave & Phase | Input Artifact | Agent Execution Action | Verifiable Evidence |
|---|---|---|---|
| **Wave 1: Phase 01** | `store.rs`, `recall.rs`, `embedding.rs`, tests | Implement A+B+C with TDD; run fmt/clippy/test; commit atomically | Test pass count; golden eval metrics; commit SHA; no server running |
| **Wave 2: Phase 02** | `eval.rs`, `impact.rs`, `server.rs`, `App.jsx`, `styles.css` | Extend eval metrics/gate, telemetry fields and Impact UI; run Rust + web build | Eval JSON assertions; impact integration test; `npm run build` output; commit SHA |
| **Wave 3: Phase 03** | `main.rs`, `mcp.rs` | Add hook profiles/lifecycle, `suggest_routes`, doctor; tests; run verify | Hook/MCP tests; bounded output assertions; commit SHA |
| **Wave 4: Phase 04** | `store.rs`, `model.rs`, `main.rs`, docs | Add confidence/lifecycle, vault export/import, README/CHANGELOG; tests; verify | Round-trip/security tests; docs diff; commit SHA |
| **Final Gate** | Full repo diff vs `feat/gui-impact-charts` | Read-only reviewer, verifier and auditor check; fix findings; final verify | `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `cd web && npm run build`; final verdict |
