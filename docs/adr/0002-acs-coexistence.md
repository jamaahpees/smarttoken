# ADR 0002 — Safe coexistence with ACS (Agnostic Config Suites)

## Status

Accepted (v0.1.x).

## Context

ACS (UIKode) orchestrates multi-agent work for Claude Code, Antigravity and Hermes: 21 personas, Session Bus, file locks, Kanban/PRD dashboard, 9Router provider routing, and a Second Brain memory ledger. SmartToken also provides memory. Installing both on one machine could conflict over configs, hooks, file locks, ports, and "who owns memory".

## Decision

- SmartToken never migrates, replaces, or writes to ACS data (DB, 9Router config/DB, hooks, Kanban).
- Integration is merge-only and marker-based: `.mcp.json`, Antigravity `mcp_config.json`, Hermes `config.yaml`, and `AGENTS.md`/`CLAUDE.md` marker blocks.
- Ownership boundary: ACS = orchestration/tasks/decisions/coordination; SmartToken = verified coding routes + evidence + scores + knowledge paths.
- Two separate Kanbans; optional one-way link via `acs_task_id` in events.
- 9Router is an optional OpenAI-compatible endpoint for user-triggered LLM compaction only.
- Update resilience: a manifest records ACS version, adapter version, target paths, backups and hashes; `smarttoken acs sync` re-applies idempotently after `acs update`; `verify` fails loudly if broken.

## Consequences

- Both tools can run side by side without port or DB conflicts.
- Config edits are auditable and backed up; uninstall is clean.
- Persona mapping and rules must be maintained when ACS renames personas/tools.
- `.smarttoken/` may need to be excluded from ACS file-lock scope if contention appears.
