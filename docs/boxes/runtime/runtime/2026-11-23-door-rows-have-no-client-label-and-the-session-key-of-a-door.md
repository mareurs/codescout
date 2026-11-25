---
kind: entry
status: open
title: Door rows have no client label, and the session key of a door row is unverified
created: 2026-11-23
entry_kind: note
log:
- '2026-11-23 open created codescout:ab5874e5-66de-42da-9a88-16ee3bebe252'
status_since: 2026-11-23
topics:
- door-rows
---

**Decision for the operator.** Label who made a door call (agent session, a person at a terminal, a script), and check `cc_session_id` on door rows.

**Today.** `friction-probe.py --rows door --adoption` counts distinct conversations by `cc_session_id` and leaves a named session out with `--exclude-session`. `client_name` is empty on 100% of door rows (2026-11-23, `call:box` and `call:py` since 2026-11-21); `cc_session_id` is filled on 99% of `call:box` rows, but its accuracy on door rows is not measured (on MCP rows it is wrong for about 31% of calls). So "other sessions use the verb" is a count of conversation keys, and cannot tell an agent from a person or a script run.

**What a label adds.** An adoption count that separates agents from people, and a way to check the key (a door call and the MCP call that started it should agree on the conversation).

**Cost.** The recorder reads the harness environment for the label; the check is a probe over rows that have both an MCP parent and a door child.
