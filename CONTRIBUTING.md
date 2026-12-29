# Contributing

Thanks for helping SmartToken. Keep changes small, tested, and auditable.

## Process per change

`spec → contract → test → implement → verify → review → audit → commit`

- Add acceptance criteria in the issue/PR.
- Write tests first for core invariants: evidence gate, secret scanner, scoring, recall budget, compact reversibility, event validation.
- Keep commits small and conventional (`feat:`, `fix:`, `docs:`, `test:`, `chore:`).

## Local checks

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd web && npm ci && npm run build
```

## Rules

- No LLM calls in hot path or background.
- No hard delete of routes/events; archive is reversible.
- No secrets in code, routes, fixtures, or logs.
- Do not copy AGPL code. Adapted MIT patterns go in `NOTICE`.
- Update docs (`docs/PRD.md`, `GLOSSARY.md`) when behavior or domain terms change.

## Pull requests

Use the PR template. Describe verification output (commands + results), not just claims.
