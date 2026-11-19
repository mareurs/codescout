---
kind: entry
status: done
title: A doc call through the door leaves no row in usage.db
closed: 2026-11-19
created: 2026-11-18
direction: code-mode
entry_kind: finding
log:
- '2026-11-18 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-19 open -> done codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: .codescout/usage.db
status_since: 2026-11-19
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

**Closed (2026-11-19).** Fixed on `experiments` at `455ec3f7c` (patch-id `a72af6e2b9516c77b1e59907ea12209a282d0d12`, the diff `30c794055..455ec3f7c` over `src/usage`, `src/cli/call.rs`, `src/mcp_resources/tool_usage.rs`, `tests/cli_call.rs` and three probe scripts): the door writes one row named `call:doc` per call that reaches the tool, into the `usage.db` of its lock root. A live check with a build of that commit on this repository: `373523|call:doc|success|<the session id>|/home/marius/work/claude/codescout|34`. Two readers of the table are still to fix, and the installed binary writes no door rows until it is rebuilt: [[2026-11-19-seven-readers-of-usage-db-would-count-call-doc-rows-as-mcp]].

**What would close it:** the door writes a row for each action, with a mark that tells it from an MCP call; or a decision that the script path is not recorded, with what replaces the count.
