---
kind: entry
status: done
title: 'codescout-consumer-boundary: a live tools/list probe measured the gate''s list instead of assuming drift'
closed: 2026-12-24
created: 2026-12-05
entry_kind: win
log:
- '2026-12-05 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** Before dispatch, I ran the consumer's own server command (`~/.cargo/bin/codescout start`, from `external consumer:src/config.ts:97`) and asked `tools/list` (probe script in the session scratchpad, not committed). Results: 20 tools; the 17 with a `workspace` property are exactly the 17 names of `external consumer:src/agent-gate.ts` `TRUSTED_TOOLS_WITH_WORKSPACE`, so there is no drift today. `references`, `symbol_at`, `call_graph` and `search_by_description` carry `readOnlyHint: true` but stay off `PROJECT_READ_TOOLS`, which confirms that MCP annotations do not express the gate's property (the answer cannot come from outside the repository). The Agent SDK's `McpServerStatus.tools` (`external consumer:node_modules/@anthropic-ai/claude-agent-sdk/sdk.d.ts:1400-1413`) gives name, annotations and `_meta`, and no `inputSchema`.

**What I did:** Dropped the "derive the pinning list at run time" option. Kept the contract test against the live binary (it can see schemas) and a run-time check of tool NAMES through `mcpServerStatus()`.

**Worth keeping:** Without the probe I would have reported drift as present and briefed a peer to build a run-time derivation that the SDK cannot support. The risk is real but future-only: the planned `--profile code-intel` tool merge in codescout.

## Closed

The work it describes has ended. Probe for one plan. (consumer pinning work recorded in docs/boxes/runtime/carbon-migration (decisions promoted))
