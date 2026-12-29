# Security Policy

## Reporting a vulnerability

Do not open a public issue for security reports. Use GitHub private vulnerability reporting on this repository, or contact the maintainers privately. Include reproduction steps, impact, and affected version.

## Scope

- Local engine (`crates/core`, `crates/app`), MCP server, HTTP API, and web GUI.
- Primary risk: memory poisoning (untrusted route content becoming trusted knowledge) and secret leakage into stored routes/evidence.

## Design controls

See [docs/security/threat-model.md](docs/security/threat-model.md). Key invariants:

- `verified` requires non-empty evidence.
- Secret patterns are rejected before save.
- No hard delete; archive is reversible and audited.
- HTTP binds loopback only.
- No outbound network calls by default.

## Supported versions

Only the latest `0.x` release receives security fixes.
