# Phase 01 - Core Storage and Retrieval Performance

**Parent Plan:** [index.md](./index.md)
**Target Modul / File:** `crates/core/src/store.rs`, `crates/core/src/recall.rs`, `crates/core/src/embedding.rs`, `crates/core/tests/store_flow.rs`, `crates/core/tests/recall_hybrid.rs`, `Cargo.toml`, `Cargo.lock`
**Parallel Wave:** Wave 1
**Authoring Agent:** acs
**Status:** IN PROGRESS
**Certified Confidence Score:** 97%
**Confidence Score:** 97%
**Created:** 2026-12-30 12:00 (UTC+7)

## 1. Objective & Scope

- In scope: A (pragmas, indexes, batched outcome stats, remove recall N+1), B (content-hash + embedding-model incremental `rebuild_from_disk`), C (safe hybrid FTS5 BM25 prefilter + dense/lexical rerank with full-scan fallback).
- Out of scope: new dependencies beyond `sha2`, LLM calls, schema changes outside core tables, GUI changes.

## 2. Architectural Design

- `Store::open` applies idempotent PRAGMAs and `CREATE INDEX IF NOT EXISTS` for event and route filters.
- `outcome_stats()` loads per-route ok/fail/last-success in one SQL aggregation; `score_route` keeps compatibility wrapper.
- `route_vec` stores SHA-256 content hash + `embed_model`; rebuild skips unchanged routes; direct saves refresh both.
- Recall builds a quoted FTS5 MATCH query from `tokenize()` terms, fetches candidates, reranks with existing similarity + cosine, and falls back to full scan on empty/no tokens/error.

## 3. Visual & Wireframe Rule

- CLI before: every open re-embeds all routes and recall runs 3 SQL queries per candidate.
- CLI after: second open upserts 0 routes; recall uses FTS prefilter + one batched stats query.

## 4. Technical Contracts

- `EMBED_MODEL_ID: &str` constant in `embedding.rs` identifying algorithm and dimension.
- `outcome_stats()` returns map of route id to ok/fail/last-success counts.
- `rebuild_from_disk() -> Result<usize>` returns number of changed routes upserted.

## 5. Test Strategy (TDD RGR)

- RED: tests for incremental second open, single-file reload, model change, special-character FTS queries, budget/persona/scope filters.
- GREEN: minimal implementation of pragmas/indexes/stats/hash/hybrid path.
- REFACTOR: extract helper functions and reuse prepared statements.

## 5b. Micro-Chunk Dispatch Units

### Chunk 1.1: Batched stats + pragmas/indexes
- **Target File(s)**: `crates/core/src/store.rs`, `crates/core/src/recall.rs`
- **Scope Boundary**: core storage and recall hot path
- **Exact Task**: add pragmas/indexes, batched outcome stats, recall uses stats.
- **Deterministic Verification**: `cargo test -p smarttoken-core recall`
- **Expected Output**: PASS

### Chunk 1.2: Incremental rebuild
- **Target File(s)**: `crates/core/src/store.rs`, `crates/core/src/embedding.rs`, `Cargo.toml`
- **Scope Boundary**: rebuild + hash/model persistence
- **Exact Task**: store SHA-256 and embed model, skip unchanged files.
- **Deterministic Verification**: `cargo test -p smarttoken-core rebuild`
- **Expected Output**: PASS

### Chunk 1.3: Hybrid FTS5 retrieval
- **Target File(s)**: `crates/core/src/recall.rs`, `crates/core/tests/recall_hybrid.rs`
- **Scope Boundary**: hybrid candidate path with safe fallback
- **Exact Task**: quoted token MATCH query, BM25 candidates, rerank, fallback.
- **Deterministic Verification**: `cargo test -p smarttoken-core hybrid`
- **Expected Output**: PASS

## 6. Definition of Done (DoD)

- [ ] All Phase 01 tests pass
- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `cargo test --workspace` passes
- [ ] Golden eval precision@k and pass rate do not regress
