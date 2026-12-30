# Glossary

- **Route** — canonical knowledge record: symptom (`problem_sig`), `task_type`, stack, persona, scope, steps, `verify_cmd`, gotchas, evidence, status. One record per route; many personas via tags.
- **Knowledge Path** — compacted summary in `paths/<id>.md` referencing canonical routes. Separate entity, versioned.
- **Event** — immutable outcome record (`verify`, `fail`, `testing`, `stale`, `archive`, `pin`). Source of truth for score. Never deleted.
- **Evidence** — reproducible proof attached to an event: command, exit code, output excerpt/hash, commit, test output, tool/library version.
- **Persona** — role configuration (`coder`, `debugger`, `reviewer`, ...): retrieval scope + answer contract. Affects scope/format, not truth.
- **Board** — Kanban view over route statuses. Drag writes an event; not an editor.
- **Recall** — retrieval: filters → similarity → score → token-budget packing → hits.
- **Compact** — user-triggered operation: cluster → canonical → merge/archive → knowledge path. Deterministic by default; LLM optional.
- **Rulepack** — versioned rules and config read by the engine; `min_engine_version` aware.
- **Scope** — `project` (default) or `global` (explicit promotion).
- **Pinned** — human-marked important route; overrides decay and gets score boost.
- **Archive** — reversible removal from active recall; no hard delete.
- **Memory Universe** — graph view of routes, paths, similarity and merge lineage.
- **Confidence** — deterministic score in 0.3-0.9 from verify/fail counts and age decay; drives lifecycle proposals, never bypasses evidence.
- **Pre-compact hook** — emits up to 3 bounded routes before context compaction so context survives compaction.
- **suggest_routes** — MCP tool returning max 3 metadata-only route summaries, re-verified against the store.
- **Vault** — portable markdown+JSON bundle with SHA-256 manifest; import verifies hashes/secrets/bounds before merge-only writes.
- **pass@k / pass^k** — eval metrics: fraction of cases passing at k, and extrapolated probability all k trials pass (`pass_at_k^3`).
