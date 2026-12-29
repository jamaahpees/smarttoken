# Compaction rules

- Compaction is user-triggered only. No background LLM calls.
- Default is deterministic:
  1. Cluster `verified` routes by `task_type + stack`.
  2. Canonical = best outcome score, then newest.
  3. Archive others with `merged_into` + archive event (evidence retained).
  4. Create `paths/<id>.md` referencing all route ids.
  5. Archive `draft` routes older than 30 days.
- Optional LLM compaction:
  - Requires a high-intelligence model chosen by the user and an explicit token budget.
  - Output is a JSON patch proposal; engine validator must accept it.
  - Dry-run first; human approves apply; sources stay reachable.
- Never delete events or evidence.
