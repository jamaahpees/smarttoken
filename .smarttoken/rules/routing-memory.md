# Routing memory rules

- Route status lifecycle: draft -> testing -> verified -> stale -> archived.
- `verified` requires non-empty evidence: command, exit code, output excerpt/hash, commit, tool version.
- Agent proposes, engine validates, human decides. No hard delete; archive is reversible.
- No secret ever stored in routes or evidence; scanner rejects before save.
- Persona affects retrieval scope and answer format, never truth.
