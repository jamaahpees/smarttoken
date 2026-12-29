# Agent rules
<!-- smarttoken:start -->
## SmartToken route memory (ACS coexistence)

- ACS owns orchestration, task Kanban, decisions, Session Bus, and 9Router. SmartToken owns verified coding routes, evidence, outcome scores, and Knowledge Paths.
- Before coding, call MCP tool `recall_route` with the task and active persona.
- After verification succeeds, call `report_outcome` with `kind: "verify"` and real evidence (command, exit code, output, commit).
- Never promote a route to verified without evidence. Never write to ACS DB or 9Router config from SmartToken.
- Details: `.smarttoken/rules/` and `docs/integrations/acs.md`.
<!-- smarttoken:end -->
