# ADR 0001 — Local-first, zero-LLM default

## Status

Accepted (v0.1.0).

## Context

Coding agents need reusable knowledge from past work. Options considered: fine-tuning, autonomous LLM memory manager, hosted memory API, or deterministic local memory.

## Decision

- SmartToken runs locally as one Rust binary with SQLite + markdown.
- No LLM call in hot path or background. Retrieval, scoring, and compaction are deterministic.
- Optional high-IQ LLM compaction stays user-triggered and off by default.
- Markdown files are the source of truth; SQLite is a derived index plus persistent events.

## Consequences

- Auditable, cheap, no hallucinated memory mutations.
- Weaker prose summaries and nuanced contradiction detection; mitigated by rules + human review.
- Embeddings (`fastembed`) are the only ML component planned for default operation.
