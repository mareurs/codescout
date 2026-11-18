# A-004 — `index(action="cancel")` cannot stop a build that `index(status)` reports as running elsewhere

- **Kind:** bug
- **Severity:** low
- **Surface:** `index(action="cancel")` / `index(action="status")`
- **Date:** 2026-11-17
- **Build:** afac1bb72

**Did:** opened a new session in the codescout repo. The companion's session-start hook found the
index 662 commits behind HEAD and spawned `codescout index --project <project>` as a detached
process. The user wanted that build stopped, so: `index(action="status")`, then
`index(action="cancel")`.

**Expected:** `cancel` stops the build that `status` reports, or, if it cannot reach another
process, says so and names the holder PID and how to stop it.

**Got:** `status` reported the build:
`"indexing": {"status": "running_elsewhere", "holder_pid": 6642}`.
`cancel` answered `{"status": "no_active_sync"}`, and the build kept running. The tool
description says cancel is a "no-op if nothing is running", so the answer reads as "nothing is
running", which contradicts the `status` call made a moment before. The build was stopped only by
finding the PID with `ps` and running `kill 6642`.

**Repro:** 1/1. Any project whose index is behind HEAD, with the companion's auto-index on: open
a session, call `index(status)` (shows `running_elsewhere` + `holder_pid`), then
`index(cancel)`.

**Evidence:** `raw/A-004-cancel-vs-status.txt`.

**Cost:** two extra tool calls and a manual `kill`; an agent that trusts `no_active_sync` would
tell the user the build had stopped while it was still running.

**Known?** No. Archived bugs `2026-08-24-index-status-lock-contention-reads-as-failed` and
`2026-09-03-a-long-reindex-cannot-be-distinguished-from-a-wedged-one` added `running_elsewhere` +
`holder_pid` to `status` and `build`; `cancel` was not covered.

**Idea:** when the index lock is held by another process, `cancel` returns
`{"status": "running_elsewhere", "holder_pid": N}` with a hint ("this server cannot cancel it;
stop PID N, or set `auto_index: false` in `.claude/codescout-companion.json` to keep the
companion from starting it"). Or the index lock could carry a cancel flag that the holder polls.
