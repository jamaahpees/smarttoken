# Compaction rules

- Compaction is user-triggered only. No background LLM calls.
- Default compaction is deterministic: cluster verified routes by task_type + stack, pick canonical by outcomes, archive others with merged_into, create knowledge path.
- Optional LLM compaction requires high-intelligence model, dry-run, validator, approval.
- Evidence and events are never deleted.
