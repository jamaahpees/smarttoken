# Context7 Integration Rules

1. Before writing code that uses a library API, query Context7 for current documentation. Do not rely on memory for API facts.
2. Save only the facts actually used as a route, not a full docs dump.
3. Route fields for docs-derived knowledge:
   - `source: context7`
   - `library_id` (e.g. `/tokio-rs/axum`)
   - `library_version`
   - `verify_cmd` whenever the fact can be verified by build/test.
4. If the repository's library version differs from `library_version`, mark the route `stale` and re-check docs before reuse.
5. Prefer Context7 over web search for library docs. Skip for general concepts and edits to code already using existing APIs.

Rule file: `.smarttoken/rules/context7.md`.

## Why

Stale library facts are the main source of confidently wrong routes. Pinning `library_version` lets the engine decay and flag them instead of serving outdated API guidance.
