---
kind: entry
status: open
title: Project 2 goes in steps, and the door records usage first
created: 2026-11-18
entry_kind: decision
log:
- '2026-11-18 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: operator, 2026-11-18, session 65d9443f
status_since: 2026-11-18
when: now
---

**Decision (operator, 2026-11-18):** the `doc` tool leaves the MCP surface in steps, not at once. The operator accepted the staged way and left the order to the session ("in pasi, cum zici").

**Answers:** [[2026-11-18-how-much-tool-surface-headroom-must-project-2-free-and-which]]. Answer A is the first removal. The later steps follow the direction [[2026-11-18-the-doc-tool-leaves-the-mcp-surface-and-ledger-work-goes]].

**The order.**

1. **The door records usage.** It changes no tool surface. It comes first because the rule of the question measures the failed calls of an action after it leaves, and that measure needs rows for the door path ([[2026-11-18-a-doc-call-through-the-door-leaves-no-row-in-usage-db]]).
2. **Answer A:** the nine actions with at most 3 calls in 14 days leave the MCP list: graft, state_at, rekey_prefix, gather, link, graph, list_stale, event_list and augment. They free 2351 characters (measured at `43b818729`). One revert undoes it. Each action must stay reachable through `codescout call doc`, and `get_guide("scripting")` must name the path.

   **This does not hold as the code stands** (found by session `305b2f32`, then read here in `src/librarian/tools/artifact.rs` and `src/cli/call.rs`): `Artifact::call` refuses an action that is not in the `action` enum of its schema (`is_unknown_action`, built from `Artifact.input_schema()`), and `codescout call doc --schema` prints the same schema (`schema_outcome`). Deleting an action from the enum removes it from the door and from `--schema` too. Step 2 therefore needs one function that gives the advertised schema without those actions. `list_tools` and the budget test (`advertised_surface` in `src/server.rs`) use it, and `Artifact::call` keeps the full enum. Where the split goes: [[2026-11-18-where-the-advertised-versus-callable-split-of-doc-goes-and]]. Session `305b2f32` reports that `list_tools` calls `advertised_mcp_tools` in `src/server.rs`, and that the budget helper `advertised_surface` should call it too; that was not read here. Removing the whole `doc` tool needs none of this, because the door finds the tool through `all_tools()` and not through the MCP registry (a claim of `305b2f32`, not read here).
3. **Identity plan E4c,** so that both paths read one store. It belongs to the identity session, not to this line.
4. **A short form for the four common actions:** `get`, `find`, `update` and `create`.
5. **The measurement without the builder sessions:** [[2026-11-18-measure-the-project-2-baseline-without-the-builder-sessions]].
6. **The next removal,** chosen from the numbers of step 5.

Step 1 gives no new room, and steps 3 to 5 do not depend on step 2, so step 2 may move earlier if the operator wants the room sooner. The cost of that move: the removal of step 2 cannot be checked by a number until step 1 is done.

**What step 1 touched in the code, as read on 2026-11-18 before the plan (the design as built differs; see the paragraph above):**

- `call_tool` in `src/cli/call.rs` runs `inner.call(ctx, input)` and returns a JSON value. It builds no `UsageRecorder`.
- `UsageRecorder` is built in `src/server.rs`. Its method `record_content` wraps a future that returns `Result<Vec<Content>>`. The door gets a JSON value, so the door needs an adapter, or a second method that takes a JSON value.
- `UsageRecorder::new` takes an agent, a debug flag, a session id, the Claude Code session id, an agent id and a tool-use id. `with_client` sets a client name. Where the door gets each value is not decided.
- A row of the door must be told from a row of the MCP server. The column `client_name` exists. Whether it takes any text is not checked.

**Not read:** the construction of the recorder in `src/server.rs` (the line-range read was refused over a symbol; the body was not read), the type `Agent`, and the choice of the project whose `usage.db` receives the row.

**Step 1 is done (2026-11-19, landed on `experiments` at `455ec3f7c`; patch-id of the code and test diff `a72af6e2b9516c77b1e59907ea12209a282d0d12`, `git diff 30c794055 455ec3f7c` over `src/usage`, `src/cli/call.rs`, `src/mcp_resources/tool_usage.rs`, `tests/cli_call.rs` and the three probe scripts).** A call through `codescout call doc` writes one row named `call:doc` into the `usage.db` of its lock root. The plan and its rulings: `docs/superpowers/plans/2026-11-18-door-records-usage.md` (R4, R7, R9 to R13). What it cost to decide the write path: the first version, with the server's heavy open, was 1.6 to 2.2 times the old door because the door is the last connection on the database and pays five fsyncs ([[2026-11-19-the-door-row-costs-33-to-195-ms-per-call-on-a-small-scratch]], [[2026-11-19-the-door-row-costs-fsync-not-the-open-five-fsyncs-per-call]]); the lean write the operator chose is within 2 to 4 % of the old door ([[2026-11-19-the-lean-door-write-meets-the-ratio-limit-in-every-condition]]). The readers of `tool_calls` are audited ([[2026-11-19-seven-readers-of-usage-db-would-count-call-doc-rows-as-mcp]]). Open after step 1: `measure-usage.py` does not yet report the door apart (it waits for session `305b2f32`); the installed binary does not write door rows until someone rebuilds (`./scripts/rb.sh` was not run, because the shared checkout held a peer's uncommitted Rust edit); a dropped door row leaves no line in `usage-dropped-rows.log` (bug file in `docs/issues/`); `RECORDER_SCOPE` says "MCP calls only" beside totals that now include door rows (bug file in `docs/issues/`). The rule of item 4 can now be measured for the nine actions of step 2: failed `call:doc` rows per action, once a rebuilt binary is running. Step 2 needs its own plan, with the advertised and callable split.

**Revisit when:** step 1 shows that the door cannot record without a change that touches the tool call path of the MCP server, or the measurement of step 5 shows that agents that did not build the runner do not use it.
