# Phase 02 - Eval Harness, Telemetry and Impact UI

**Parent Plan:** [index.md](./index.md)
**Target Modul / File:** `crates/app/src/eval.rs`, `crates/app/src/main.rs`, `crates/core/src/impact.rs`, `crates/core/src/model.rs`, `crates/core/src/store.rs`, `crates/app/src/server.rs`, `web/src/App.jsx`, `web/src/styles.css`
**Parallel Wave:** Wave 2
**Authoring Agent:** acs
**Status:** PENDING
**Certified Confidence Score:** 97%
**Confidence Score:** 97%
**Created:** 2026-12-30 12:00 (UTC+7)

## 1. Objective & Scope

- In scope: E (precision@k, recall@k, MRR, pass@k/pass^k, latency p50/p95, JSON, regression gate exit code, synthetic library generator), F (recall telemetry candidate/cache/top-route fields, eval_run table, retention prune, Impact UI trend/history), conditional D (in-process cache only if measurement justifies).
- Out of scope: new UI libraries, invented cost numbers.

## 2. Architectural Design

- Eval emits structured JSON metrics and supports `--gate` baseline comparison.
- Recall logs candidate count and top route; `impact` exposes p95 trend and eval history.
- UI uses existing design tokens and accessible tables.

## 3. Visual & Wireframe Rule

- Impact tab: p95 latency trend and eval history table using 8pt grid, WCAG AA contrast, reduced-motion safe.

## 4. Technical Contracts

- Eval JSON keys: `mean_precision_at_k`, `mean_recall_at_k`, `mrr`, `pass_at_k`, `pass_pow_k`, `latency_p50_ms`, `latency_p95_ms`, regression exit code non-zero on drop.
- `ImpactReport` extended with bounded trend/history fields.

## 5. Test Strategy (TDD RGR)

- RED: tests for eval metric fields, gate exit code, impact new fields, secret redaction.
- GREEN: implement eval metrics/gate and telemetry extensions.
- REFACTOR: share percentile helper.

## 5b. Micro-Chunk Dispatch Units

### Chunk 2.1: Eval harness 2.0
- **Target File(s)**: `crates/app/src/eval.rs`, `crates/app/src/main.rs`
- **Scope Boundary**: eval metrics and CLI gate
- **Exact Task**: add recall@k, MRR, pass@k/pass^k, latency p50/p95, `--gate`, synthetic library flag.
- **Deterministic Verification**: `cargo test -p smarttoken-app eval`
- **Expected Output**: PASS

### Chunk 2.2: Telemetry + Impact UI
- **Target File(s)**: `crates/core/src/impact.rs`, `crates/core/src/store.rs`, `crates/app/src/server.rs`, `web/src/App.jsx`, `web/src/styles.css`
- **Scope Boundary**: impact telemetry API and UI
- **Exact Task**: add telemetry fields/eval_run and render trend/history.
- **Deterministic Verification**: `cargo test --workspace && cd web && npm run build`
- **Expected Output**: PASS

## 6. Definition of Done (DoD)

- [ ] Eval metrics and regression gate tested
- [ ] Impact API/UI extends with p95 trend and eval history
- [ ] `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cd web && npm run build` pass
