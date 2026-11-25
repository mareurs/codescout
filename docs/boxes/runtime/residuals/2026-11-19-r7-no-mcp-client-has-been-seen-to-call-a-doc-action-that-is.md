---
kind: entry
status: done
title: 'R7: no MCP client has been seen to call a doc action that is outside the advertised enum'
closed: 2026-11-19
created: 2026-11-19
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-19 open -> done codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: docs/superpowers/plans/2026-11-19-nine-doc-actions-leave-the-mcp-list.md
status_since: 2026-11-19
---

Step 2 landed on `experiments` at `1ac4fdc95`. `tools/list` advertises nine `doc` actions; nine more stay callable. The server validates no enum (a codescout in-process test, `a_hidden_action_still_reaches_its_arm_over_the_server_call_path` in `src/server.rs`, covers the dispatch path). No real MCP client has been seen to send a call whose action is outside the advertised enum, so a client may refuse it.

**What closes it:** run `./scripts/rb.sh` and `/mcp` (operator's go; `rb.sh` is blocked while a peer's uncommitted Rust file sits in the shared checkout), load the `doc` schema (expect 9 actions and no `from_id`), then call `doc(action="graph", id=<real id>, depth=1)` over the wire. Do it on Claude Code and on Codex. Also run `codescout call doc '{"action":"list_stale"}'` and read the new `call:doc` row in `usage.db`.

**If a client refuses:** revert `1d1ceccbb` (one commit) and rewrite the call sites in guides, hints and skills, which is the costlier path. Record the result in the decision entry `2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first`.

**Instrument limit:** one call on one client says nothing about another client or version.

**Closed 2026-11-19:** both clients passed. Claude Code (a headless `claude -p --model haiku` run, measured from `claude-plugins`) and Codex 0.170.0 (`codex exec --ignore-user-config`, measured from this repository) read the nine-action list and still ran `doc(action="list_stale", limit=1)`; the server returned a result. Details and the approval-policy confound of the first Codex run: the decision entry `2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first`. A later client version may behave differently; if one does, the way out is the revert of `1d1ceccbb`.
