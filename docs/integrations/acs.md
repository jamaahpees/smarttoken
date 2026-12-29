# ACS (Agnostic Config Suites) Integration

SmartToken coexists with [ACS](https://uikode.com/acs/) — no migration, no shared DB, no cross-writes.

## Division of ownership

| ACS | SmartToken |
| --- | --- |
| Multi-agent orchestration, 21 personas, Session Bus, file locks, Exit Code 2 armor | Verified route memory: steps, `verify_cmd`, evidence, outcome scores |
| Kanban tasks / PRD blueprints (:20130) | Route Board (`draft → testing → verified → stale → archived`) |
| Second Brain decisions/tasks, AST/trigram code intel | Knowledge Paths, Memory Universe, recall within token budget |
| 9Router provider gateway (:20128) | Optional LLM compaction via 9Router endpoint; config untouched |

## Ports

| Service | Port |
| --- | --- |
| ACS dashboard | 20130 |
| 9Router | 20128 |
| SmartToken API/GUI | 4317 |
| SmartToken pre-routing proxy | 4318 |

## Commands

```bash
smarttoken acs preflight     # read-only: detect ACS, ports, target files
smarttoken acs install       # backup + merge MCP entries + rules block + manifest
smarttoken acs status        # manifest + per-target checks
smarttoken acs verify        # exit non-zero if integration is broken
smarttoken acs sync          # idempotent re-apply after `acs update`
smarttoken acs uninstall     # remove SmartToken entries/markers only
```

## What `install` touches (merge-only, with backup)

- `<repo>/.mcp.json` — adds `mcpServers.smarttoken` (`command: smarttoken`, `args: ["mcp"]`, `SMARTTOKEN_ROOT`).
- `<repo>/AGENTS.md` (and `CLAUDE.md` if present) — adds/replaces the marker block `<!-- smarttoken:start/end -->` with ACS coexistence rules.
- `~/.gemini/antigravity/mcp_config.json` and `~/.gemini/antigravity-cli/mcp_config.json` (if present) — adds `mcpServers.smarttoken`.
- `~/.hermes/config.yaml` (if present) — inserts `smarttoken` under `mcp_servers`.
- Manifest: `.smarttoken/integrations/acs.json` (local, gitignored).
- Backups: `.smarttoken/backups/acs-<timestamp>/` (local, gitignored).

It never modifies ACS databases, 9Router config/DB, ACS hooks, or existing MCP entries.

## Surviving ACS updates

`acs update` may rewrite rules/configs. After an update run:

```bash
smarttoken acs sync
```

- Adapter version is recorded in the manifest (`adapter_version`), along with the detected ACS version.
- `sync` re-adds missing MCP entries and rule blocks, keeps ACS changes, and is idempotent.
- `smarttoken acs verify` is suitable for CI or a health check.

## Guardrails

- **Config**: JSON merge preserves unknown keys; Markdown uses marker blocks; Hermes YAML inserts/removes only the `smarttoken` block.
- **Hooks**: SmartToken does not edit ACS hooks (Exit Code 2 / collision armor stay intact).
- **File locks**: SmartToken writes only under `.smarttoken/`; exclude `.smarttoken/` from ACS lock scope if ACS reports contention.
- **Memory boundary**: no auto-import from ACS Second Brain. Manual import creates a `draft` and still requires evidence before `verified`.
- **Kanban**: two boards; link one-way via `acs_task_id` in events; no status sync.
- **Provider**: 9Router is used only when the user runs `compact --base-url http://127.0.0.1:20128/v1 --model <combo>`; off by default.

## Persona mapping (ACS specialist → SmartToken persona)

| ACS | SmartToken |
| --- | --- |
| Project Lead / CEO | planner |
| System Architect | architect |
| TDD Executor | coder |
| Runtime Debugger | debugger |
| Independent Verifier / Test Suite Engineer | reviewer / tester |
| Security Reviewer | security |
| Dependency Planner | planner |
| Code Simplifier | refactorer |
| Git & Lock Master | ops |
| Technical Writer | documenter (optional) |

## Rollback

`smarttoken acs uninstall` removes only SmartToken entries and marker blocks, then deletes the manifest. Data in `.smarttoken/routes` and `.smarttoken/data` is untouched. Backups remain under `.smarttoken/backups/`.
