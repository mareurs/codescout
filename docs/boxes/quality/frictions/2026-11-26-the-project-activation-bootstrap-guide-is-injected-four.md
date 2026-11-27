---
kind: entry
status: duplicate
title: The project-activation-bootstrap guide is injected four times in one session although it says it is injected on the first call only
tags:
- context-pollution
- guides
closed: 2026-11-27
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
- '2026-11-27 inbox -> duplicate codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: low
status_since: 2026-11-27
tool: get_guide auto-injection
---

**What happened:** Session e3d5a776 (one session id, one MCP server) holds the guide block `auto-injected get_guide('project-activation-bootstrap')` four times, in tool results at rows 38, 731, 2394 and 2549. The block says "first call this session" and "Do NOT re-call". Only the last one follows the compaction at row 2497.

**Measured:** the block is 1.2 to 1.5 KB each time. In the same session `progressive-disclosure` was injected as three sections in one result (row 130) and `symbol-navigation` once.

**Measured later:** the four injections follow a grep (row 38), a run_command (731), a read_file (2394) and a read_file (2549). The gap since the previous tool result was 7.75 h, 2.8 min and 0.7 s for rows 731, 2394 and 2549, so idle time does not explain them. The cause is still unknown: the guide state may live per server process and a process restart (the diagnostic logs show a rebuilt binary replacing a running server on this day) would reset it, but no restart was matched to these rows.

**Worth keeping:** a once-per-session injection should be keyed so a restart does not repeat it, or it should be dropped before compaction only.

## Closed

Duplicate of 2026-11-26-bootstrap-guide-re-sent-59-times-in-48-h-27-on-a-server: the four injections follow server restarts, which that entry measured and the restart reminder (16e55fb8f) now shortens.
