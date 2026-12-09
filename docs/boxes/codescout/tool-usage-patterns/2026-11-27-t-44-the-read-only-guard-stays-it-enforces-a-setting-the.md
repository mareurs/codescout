---
kind: entry
status: open
title: 'T-44: the read-only guard stays: it enforces a setting the operator chose, and its remedy works in one turn'
created: 2026-11-27
entry_kind: observation
log:
- '2026-11-27 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
status_since: 2026-11-27
---

**Verdict:** no change. A write refused with `File writes are disabled` (family `write_blocked_read_only`) is the answer to an explicit `read_only` activation or setting. Refusing is what that setting means; the guard is not a default the agent trips over.

**Measured** (all `usage.db` under `~/work`, rows from 2026-11-21, script `ro_next.py` attached):
- 65 refusals, 6.8 per 10k calls: `create_file` 33, `edit_file` 19, `edit_code` 12, `memory` 1. By project: `codescout` 42, `claude-plugins` 12, the rest worktrees.
- Next call of the same session: 26 repeat the same tool with `workspace=` (the remedy the refusal names), 1 replays the `@ack_*` handle, 22 go to `run_command` (a shell write is the way around the setting), 8 repeat the call with no pin, 5 call `workspace`.

**Why not relax it:** the guard has one remedy that works in one extra turn (a pin, or the handle that keeps the payload), and the refusal text names it. The 22 calls to `run_command` after a refusal are a second route the setting does not close; whether to close it is the operator's question, not an agent-friction one.

**Not measured:** who set `read_only` in the 42 `codescout` refusals (an activation by hand, or a mode such as peer-serve); whether the shell route writes what the refused call would have written.

Session: 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-27. Relates to [[T-37]], [[T-38]].
