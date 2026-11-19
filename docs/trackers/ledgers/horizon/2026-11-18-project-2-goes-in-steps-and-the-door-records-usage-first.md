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

**Step 2 is landed (2026-11-19, `experiments` at `1ac4fdc95`, a fast-forward of eight commits `0e4ebc910` to `1ac4fdc95`; patch-id of the code diff `00f232386b8ae274ecffb015b642acfdd319a06d`, `git diff 7076230f7 1ac4fdc95`, 10 files, +672/-70).** The split is built as step 2 above describes: `Artifact.input_schema()` stays the full 18-action callable schema; `advertised_schema` in `src/librarian/advertised.rs` (table `DOC_HIDDEN`: nine actions, 17 parameters) subtracts only inside `advertised_mcp_tools`; the budget helper `advertised_surface` counts what `advertised_mcp_tools` returns; `callable_actions()` replaces `advertised_actions()`. Measured: advertised surface 57443 to 55008 characters (the `doc` schema 18119 to 15684; 2435 freed = 2351 of the first measure + 84 from labels of kept parameters), budget constant `TOOL_SURFACE_CHAR_BUDGET` kept at 57_574 on purpose, headroom 2566. The guide `get_guide("scripting")` names the nine actions and `codescout call doc --schema`. Plan and rulings R1 to R7: `docs/superpowers/plans/2026-11-19-nine-doc-actions-leave-the-mcp-list.md`. Gate green on the reviewed head and again on `1ac4fdc95`. **Open after step 2:** (1) **R7 is unverified**: no MCP client has been seen to call an action outside the advertised enum. The server validates no enum (a codescout in-process test covers the dispatch path, not a real client). It needs `./scripts/rb.sh` and `/mcp`, then `doc(action="graph", id=<id>, depth=1)` over the wire, on Claude Code and on Codex; if a client refuses, revert `1d1ceccbb` and rewrite the call sites in guides, hints and skills. (2) The companion repository's legality suite reads `tools/list` and fails on nine skill examples once the binary is rebuilt; design and acceptance: `claude-plugins` spec `docs/superpowers/specs/2026-11-19-skill-call-legality-reads-the-callable-doc-schema-design.md` (id `054a59826c4caa91`, commit `claude-plugins:d706906`). (3) Prose of advertised descriptions still names hidden parameters (the `augment` text says "see the top-level `merge` property"; `force`, `limit` and `fields` too). (4) `LibrarianServer` (`src/librarian/server.rs`) and `map_tool_result` have no callers. (5) The measure of the rule for the nine actions (failed calls per action, MCP and `call:doc`) starts when a rebuilt binary runs; read it 14 days later.

**Revisit when:** step 1 shows that the door cannot record without a change that touches the tool call path of the MCP server, or the measurement of step 5 shows that agents that did not build the runner do not use it.
