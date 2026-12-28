---
kind: entry
status: open
title: At session start Claude Code announces all 13 codescout tools as deferred, though 8 are pinned and already in the prompt
created: 2026-12-28
entry_kind: residual
log:
- '2026-12-28 open created codescout:anonymous'
status_since: 2026-12-28
---

Measured 2026-12-28 on this repository's transcripts of the last 14 days (all profiles): in 50 of 55 main sessions with a delta, the first `deferred_tools_delta` names pinned tools of codescout-companion `hooks/core/pin.mjs`. 12 main sessions then ran ToolSearch for a pinned tool (19 calls). Subagents get a correct delta (0 of 391 name a pinned tool), yet 77 of 391 ran ToolSearch for one; 64 of the 77 are on Claude Code 2.1.346, 13 of 141 on later versions. Cost: one request each. Cause not established (possibly the mod's `tool.describe` hook registers after the first delta). Not worked on.

**Promoted from:** scratch box of session ad5e0942-a8e5-49f6-b478-80972e2b1e72, entry 2026-12-28-at-session-start-claude-code-announces-all-13-codescout (moved by the root view of session _codex-01a2b98b-af1b-7f72-9630-b760089683c6)
