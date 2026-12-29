## What

## Why

## Verification

- [ ] `cargo fmt --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `cd web && npm run build`
- [ ] Evidence / output pasted below

```
<commands + results>
```

## Security / audit

- [ ] No secrets added
- [ ] No hard delete of routes/events
- [ ] No LLM call in hot path/background
- [ ] Docs/glossary updated if behavior or domain terms changed
