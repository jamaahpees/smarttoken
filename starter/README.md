# SmartToken Starter Pack

Copy this folder into a new repository, or run `smarttoken init` which creates the same layout.

```
AGENTS.md                     short rule block for any coding agent
.smarttoken/
  config.toml                 recall budget, optional compactor model, personas
  smarttoken.lock             engine + schema version pin
  rules/routing-memory.md     lifecycle, evidence, actors
  rules/context7.md           library docs rule
  rules/compaction.md         deterministic vs optional LLM compaction
  routes/_template.md         route template
prompts/
  extract-route.md            prompt for turning a session into a draft route
  compact-routes.md           prompt for optional high-IQ LLM compaction
```

Start:

```bash
smarttoken init        # or copy this pack, then:
smarttoken setup
smarttoken serve
```
