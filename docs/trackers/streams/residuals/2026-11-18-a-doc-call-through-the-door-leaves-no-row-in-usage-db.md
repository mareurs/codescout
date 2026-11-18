---
kind: entry
status: open
title: A doc call through the door leaves no row in usage.db
created: 2026-11-18
direction: code-mode
entry_kind: finding
log:
- '2026-11-18 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: .codescout/usage.db
status_since: 2026-11-18
---

**What we learned:** a `doc` action that runs through `codescout call doc`, or through `codescout.doc.*` in a script or a verb, writes no row in the table `tool_calls` of `.codescout/usage.db`. Only a call through the MCP server writes one.

**How it was checked (2026-11-18, release binary of this checkout):** the session `65d9443f` made these calls and then read its own rows with `tool_name = 'doc'`.

- Two `codescout call doc` calls with the action `get`, at 19:21:58 and 19:22:07 UTC: no row.
- Eight `doc.create` calls made by the verbs `codescout box residuals add` and `codescout box horizon add`, between 19:30 and 19:32 UTC: no row. The eight entries exist and are committed.
- One `doc` call with the action `create` through the MCP server, at 19:27:28 UTC: one row, with `client_name` `claude-code` and a latency of 39 ms.

**What it changes:**

- Usage of the script path can be counted only by the text of a `run_command`, which is a lower bound. An exact count per action is not possible today.
- Every `doc` action that leaves the MCP tool list also leaves `usage.db`: its calls, its latency and its failures. The question [[2026-11-18-how-much-tool-surface-headroom-must-project-2-free-and-which]] proposes, as item 4 of its rule, to watch the failed calls of an action after it leaves. That item cannot be measured for a call through the door.
- The skill `analyze-usage` and the dashboard read the same table, so they lose the same calls.

**What the check cannot see:** it read one checkout's `usage.db` on one machine. A grep of `src/cli/call.rs` and `src/cli/mod.rs` for `usage` and `recorder` finds nothing, which agrees with the observation; the code of the door was not read beyond that grep. A row whose `client_name` is null is not a door call: such rows exist from before 2026-11-13 and from one session on 2026-11-18 (348 rows, 251 of them `delete`), and that session was not identified.

**What would close it:** the door writes a row for each action, with a mark that tells it from an MCP call; or a decision that the script path is not recorded, with what replaces the count.
