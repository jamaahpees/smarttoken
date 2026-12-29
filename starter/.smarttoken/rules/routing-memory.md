# Routing memory rules

- Lifecycle: `draft -> testing -> verified -> stale -> archived`.
- `verified` requires non-empty evidence: command, exit code, output excerpt/hash, commit, test output, tool/library version.
- Actors: agent proposes, engine validates, human decides. Agent cannot promote to `verified` without evidence.
- Evidence is immutable. No hard delete. Archive is reversible (`merged_into` / `superseded_by`).
- No secret in routes or evidence; the scanner rejects before save.
- Persona affects retrieval scope and answer format, never truth.
- Pinned routes are human-marked important and override decay.
- Scope: `project` default; `global` only by explicit promotion.
