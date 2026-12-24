---
kind: entry
status: done
title: Door rows have no client label, and the session key of a door row is unverified
closed: 2026-12-24
created: 2026-11-23
entry_kind: note
log:
- '2026-11-23 open created codescout:ab5874e5-66de-42da-9a88-16ee3bebe252'
- '2026-12-24 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-24
topics:
- door-rows
---

**Decision for the operator.** Label who made a door call (agent session, a person at a terminal, a script), and check `cc_session_id` on door rows.

**Today.** `friction-probe.py --rows door --adoption` counts distinct conversations by `cc_session_id` and leaves a named session out with `--exclude-session`. `client_name` is empty on 100% of door rows (2026-11-23, `call:box` and `call:py` since 2026-11-21); `cc_session_id` is filled on 99% of `call:box` rows, but its accuracy on door rows is not measured (on MCP rows it is wrong for about 31% of calls). So "other sessions use the verb" is a count of conversation keys, and cannot tell an agent from a person or a script run.

**What a label adds.** An adoption count that separates agents from people, and a way to check the key (a door call and the MCP call that started it should agree on the conversation).

**Cost.** The recorder reads the harness environment for the label; the check is a probe over rows that have both an MCP parent and a door child.

## Closed

Implemented in `6d6b06ddd98735c7c5f485cc70f1ad7e8eb6ceb6` (patch-id `28e2b41beefff82d9cb9f67de70aace3f02725e4`): CLI door calls (`codescout box`, `codescout call`, `codescout doc`, `codescout py`) now resolve `tool_calls.client_name` across five tiers (`--client <name>` > `CODESCOUT_CLIENT` > `CODESCOUT_CALLER` as `door:<caller>` > unambiguous native agent harness `door:agy` / `door:claude-code` / `door:codex` > `"door"` fallback for terminal/unlabelled runs), propagating an explicit `--client` flag to nested Python/door subprocesses.

`scripts/friction-probe.py --rows door` now reads `client_name`, supports `--client` / `--exclude-client` / `--agents-only`, reports `door_clients`, and runs `verify_door_session_key` comparing door rows against enclosing MCP `run_command` parent intervals. Live 7-day measurement on `.codescout/usage.db` (2026-12-24, 8,843 non-hook door rows with `cc_session_id`): 6,092 had a single enclosing MCP `run_command` parent, of which 4,095 (67.2%) matched on root `cc_session_id` (3,777 exact) — matching the known ~31% startup-frozen `cc_session_id` drift on MCP parent rows — while 1,411 ran outside any MCP `run_command` (native shell), 1,336 overlapped multiple concurrent `run_command` intervals (1,221 matching one parent's root), and 4 explicit shell session-override commands were excluded.
