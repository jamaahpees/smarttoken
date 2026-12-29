# Changelog

All notable changes to this project are documented here. Format based on Keep a Changelog; versioning follows SemVer.

## [0.1.0] - 2026-12-29

### Added

- Rust workspace: `smarttoken-core` (store, recall, score, deterministic compact) and `smarttoken` binary (CLI, HTTP API, MCP stdio).
- Markdown routes (`routes/*.md`) with frontmatter, evidence-gated `verify`, event history, secret scanner.
- Recall with token budget packing and `tokens_used` reporting.
- Deterministic compaction: verified clusters → knowledge paths, stale draft archive, reversible.
- Local web GUI: Board, Routes, Recall playground, Compact wizard, Memory Universe graph.
- MCP stdio tools: `recall_route`, `get_route`, `list_routes`, `save_route`, `report_outcome`, `compact_estimate`, `compact_apply`.
- Starter pack, docs (PRD, techstack, codebase guide, Context7, glossary, threat model, ADR).
- CI workflows, issue/PR templates, dependabot, security policy, MIT license.
