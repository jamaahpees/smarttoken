# Security & Threat Model (MVP)

MVP posture: local, single-user, loopback only. No telemetry, no outbound network calls by default.

## Assets

- Route content, evidence, events, and their integrity (memory poisoning is the primary risk).
- Local filesystem under the repo and `~/.smarttoken/`.
- Optional provider API keys (only read from env/file when user runs LLM compaction).

## Threats and controls

| Threat | Control |
| --- | --- |
| Memory poisoning (wrong/malicious route) | Evidence required for `verified`; deterministic validator; human approval for compact; reversible archive; audit events |
| Prompt injection via route content | Routes are treated as data; GUI renders as escaped text, not HTML/instructions |
| Secret leakage into routes/evidence | Secret scanner rejects patterns (`sk-`, `ghp_`, `AKIA`, private keys, credential assignments) before save and in evidence |
| Path traversal / arbitrary file write | Files written only under `.smarttoken/routes` and `.smarttoken/paths` with generated IDs |
| SQL injection | Prepared statements only (`rusqlite` params) |
| XSS in GUI | React escapes by default; no `dangerouslySetInnerHTML`; CSP header planned |
| Unauthorized local access | HTTP binds `127.0.0.1`; optional bearer token (`SMARTTOKEN_TOKEN`) enforced on `/api/*` and `/mcp`; MCP stdio local |
| Compact patch abuse | Deterministic apply in MVP; LLM patches later must pass schema + invariant validator + dry-run + approval |
| Supply chain | Cargo.lock / package-lock committed; `cargo audit`, `npm audit`, gitleaks in CI |
| License contamination | MIT project; no AGPL code copied (see NOTICE) |

## Accepted risks (MVP)

- No encryption at rest (local disk trust assumed).
- No multi-user authentication/authorization.
- Bearer token is opt-in via env; default local mode is loopback-only without auth. GUI does not yet send a token when one is set.
- LLM compaction sends route content to the user-chosen provider only when explicitly invoked.
- Token estimation is approximate (`chars / 4`), not a provider tokenizer.

## Release gate

Before any release: `cargo audit`, `npm audit`, secret scan clean, evidence-gate tests pass, no high/critical findings.
