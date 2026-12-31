# Phase 04 - Route Confidence, Portable Vault and Docs

**Parent Plan:** [index.md](./index.md)
**Target Modul / File:** `crates/core/src/store.rs`, `crates/core/src/recall.rs`, `crates/core/src/impact.rs`, `crates/core/src/model.rs`, `crates/app/src/main.rs`, `crates/app/src/server.rs`, `web/src/App.jsx`, `README.md`, `CHANGELOG.md`
**Parallel Wave:** Wave 4
**Authoring Agent:** acs
**Status:** READY
**Certified Confidence Score:** 97%
**Confidence Score:** 97%
**Created:** 2026-12-30 12:00 (UTC+7)

## 1. Objective & Scope

- In scope: H (route confidence score from verify/fail events with injectable clock decay, project/global scope, CLI promote/prune/evolve, verified only via evidence event), I (portable vault export/import markdown+JSON manifest SHA-256, secret scan, bounded size, no hard delete, never writes ACS/9Router), docs README/CHANGELOG/NOTICE.
- Out of scope: automatic promotion without evidence.

## 2. Architectural Design

- Confidence computed deterministically from outcome stats and age decay; injectable clock for tests.
- Vault bundle exports selected routes and manifest; import verifies hashes and scans secrets before merging.

## 3. Visual & Wireframe Rule

- CLI lifecycle commands report clear status transitions; docs summarize new commands.

## 4. Technical Contracts

- `confidence` in 0..1, verified status only with verify evidence.
- Vault manifest contains file list, SHA-256 per file, version.
- Import rejects tampered hash or secret-bearing content.

## 5. Test Strategy (TDD RGR)

- RED: tests for no-evidence promotion rejection, decay determinism, promote/prune/evolve, export/import round-trip, tamper/secret rejection.
- GREEN: implement lifecycle + vault.
- REFACTOR: shared hash helpers.

## 5b. Micro-Chunk Dispatch Units

### Chunk 4.1: Route confidence lifecycle
- **Target File(s)**: `crates/core/src/store.rs`, `crates/core/src/recall.rs`, `crates/core/src/model.rs`, `crates/app/src/main.rs`
- **Scope Boundary**: confidence calculation and CLI lifecycle
- **Exact Task**: compute deterministic decayed confidence, evidence-gated promote/prune/evolve.
- **Deterministic Verification**: `cargo test -p smarttoken-core confidence`
- **Expected Output**: PASS

### Chunk 4.2: Portable vault + docs
- **Target File(s)**: `crates/core/src/store.rs`, `crates/app/src/main.rs`, `README.md`, `CHANGELOG.md`
- **Scope Boundary**: export/import bundle and docs
- **Exact Task**: bundle manifest/hash/secret scan, CLI vault export/import, README/CHANGELOG.
- **Deterministic Verification**: `cargo test --workspace && cargo build --workspace`
- **Expected Output**: PASS

## 6. Definition of Done (DoD)

- [x] Evidence-gated lifecycle tested
- [x] Vault round-trip/tamper/secret tests pass
- [x] README and CHANGELOG updated with accurate claims
- [x] All verification commands pass
