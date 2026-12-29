# Agent rules

<!-- smarttoken:start -->
## SmartToken route memory

- Before coding, call MCP tool `recall_route` with the task (and active persona) to reuse verified routes.
- After verification succeeds, call `report_outcome` with `kind: "verify"` and real evidence (command, exit code, output excerpt, commit).
- Never promote a route to verified without evidence. Details: `.smarttoken/rules/`.
<!-- smarttoken:end -->

