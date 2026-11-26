---
kind: entry
status: inbox
title: The project-activation-bootstrap guide is injected four times in one session although it says it is injected on the first call only
tags:
- context-pollution
- guides
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: low
status_since: 2026-11-26
tool: get_guide auto-injection
---

**What happened:** Session e3d5a776 (one session id, one MCP server) holds the guide block `auto-injected get_guide('project-activation-bootstrap')` four times, in tool results at rows 38, 731, 2394 and 2549. The block says "first call this session" and "Do NOT re-call". Only the last one follows the compaction at row 2497.

**Measured:** the block is 1.2 to 1.5 KB each time. In the same session `progressive-disclosure` was injected as three sections in one result (row 130) and `symbol-navigation` once.

**Unverified:** why rows 731 and 2394 re-inject (an MCP restart or reconnect is a guess, not checked).

**Worth keeping:** a once-per-session injection should be keyed so a restart does not repeat it, or it should be dropped before compaction only.
