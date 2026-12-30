# Phase 03 - Hook Profiles, suggest_routes MCP and Doctor

**Parent Plan:** [index.md](./index.md)
**Target Modul / File:** `crates/app/src/main.rs`, `crates/app/src/mcp.rs`, `crates/app/src/server.rs`
**Parallel Wave:** Wave 3
**Authoring Agent:** acs
**Status:** PENDING
**Certified Confidence Score:** 97%
**Confidence Score:** 97%
**Created:** 2026-12-30 12:00 (UTC+7)

## 1. Objective & Scope

- In scope: G (`hook pre-compact`, `hook user-prompt`, `SMARTTOKEN_HOOK_PROFILE`, `SMARTTOKEN_DISABLED_HOOKS`, timeout fail-open, `--dry-run`, installer non-overwrite), J (MCP `suggest_routes` top-3 metadata-only summaries with store re-verification), K (`doctor` integrity/drift/db-size/prune hints bounded read-only).
- Out of scope: overwriting existing user hooks/MCP entries or ACS/9Router data.

## 2. Architectural Design

- Hook dispatcher reads env profile/disabled list and times out gracefully.
- `suggest_routes` returns bounded metadata with re-verified existence.
- Doctor uses read-only SQLite checks.

## 3. Visual & Wireframe Rule

- CLI hooks emit bounded plain text; `--dry-run` prints planned action without side effects.

## 4. Technical Contracts

- `SMARTTOKEN_HOOK_PROFILE=minimal|standard|strict`; `SMARTTOKEN_DISABLED_HOOKS` comma list.
- MCP tool `suggest_routes` input `{query, persona?, max?}` returns `{suggestions:[{id, problem_sig, status, tokens_estimated}]}` max 3.
- Doctor output sections: integrity, drift, size, prune hints.

## 5. Test Strategy (TDD RGR)

- RED: tests for profile/disabled/dry-run, suggest_routes bounds, doctor diagnostics.
- GREEN: implement hooks/MCP/doctor.
- REFACTOR: shared hook config parser.

## 5b. Micro-Chunk Dispatch Units

### Chunk 3.1: Hook lifecycle and profiles
- **Target File(s)**: `crates/app/src/main.rs`
- **Scope Boundary**: hook commands and installer
- **Exact Task**: add pre-compact/user-prompt hooks, profiles, disabled list, dry-run, fail-open timeout.
- **Deterministic Verification**: `cargo test -p smarttoken-app hook`
- **Expected Output**: PASS

### Chunk 3.2: suggest_routes MCP
- **Target File(s)**: `crates/app/src/mcp.rs`
- **Scope Boundary**: MCP tool definition and dispatch
- **Exact Task**: add metadata-only top-3 `suggest_routes` with existence re-check.
- **Deterministic Verification**: `cargo test -p smarttoken-app suggest_routes`
- **Expected Output**: PASS

### Chunk 3.3: Doctor diagnostics
- **Target File(s)**: `crates/app/src/main.rs`
- **Scope Boundary**: read-only diagnostics
- **Exact Task**: extend doctor with integrity, drift, size, prune hints.
- **Deterministic Verification**: `cargo test -p smarttoken-app doctor`
- **Expected Output**: PASS

## 6. Definition of Done (DoD)

- [ ] Hook profile/disabled/dry-run/timeout tested
- [ ] suggest_routes bounded and re-verified
- [ ] doctor bounded read-only diagnostics tested
- [ ] Verification commands pass
