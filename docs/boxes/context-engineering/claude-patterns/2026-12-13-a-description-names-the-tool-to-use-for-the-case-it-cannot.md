---
kind: entry
status: open
title: A description names the tool to use for the case it cannot handle
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:codescout codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: Claude Code/WebFetch; easel/chart
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `WebFetch`: "Fails on authenticated/private URLs — use an authenticated MCP tool or `gh` for those instead. claude.ai artifact links … read them with mcp__claude-artifacts__read_artifact". `chart`: "a call that leaves a choice open is refused with the columns that were found, so call again."

**Pattern:** the known failure and its alternative are stated before the first call, so the agent skips the failing try.

**codescout:** has. The `call_graph` description: "For all refs (not call-filtered) use `references`." The `symbol_at` description: "Pass `col` … fall back to `identifier`". The Iron Laws in `src/prompts/source.md` (segments `iron-law-full-read` to `iron-law-subagent-brief`) pair each banned call with the tool to use.
