# Prompt: optional high-IQ compaction (off by default)

Input: a cluster of verified routes (JSON) with ids, steps, verify_cmd, gotchas, and outcome counts.

Task: propose a single knowledge path. Do not invent steps. Keep every unique gotcha and every verification command. If two routes conflict (different verify_cmd or incompatible versions), do NOT merge them — return `"conflict": true` with a short reason.

Output strict JSON:

```json
{
  "canonical_id": "rt-...",
  "merged_from": ["rt-..."],
  "archive": ["rt-..."],
  "title": "...",
  "steps": ["..."],
  "gotchas": ["..."],
  "verify_cmd": ["..."],
  "confidence": 0.0,
  "conflict": false,
  "reason": "..."
}
```

The engine validates the patch (ids exist, evidence preserved, reversible, verified-only) before applying. Human approves apply.
