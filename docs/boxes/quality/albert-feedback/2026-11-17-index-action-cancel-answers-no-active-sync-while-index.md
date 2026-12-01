---
kind: entry
status: fixed
title: index(action="cancel") answers no_active_sync while index(status) reports a build running_elsewhere, and the build keeps running
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: bug
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 open -> known codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 known -> fixed codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: low
status_since: 2026-11-17
surface: index(action=cancel) and index(action=status)
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-004, reported 2026-11-17.

**Did:** Opened a new session in the codescout repository. The companion's session-start hook found the index 662 commits behind HEAD and spawned `codescout index --project <project>` as a detached process. The user wanted the build stopped, so: `index(action="status")`, then `index(action="cancel")`.

**Expected:** `cancel` stops the build that `status` reports. If it cannot reach another process, it says so and names the holder PID and how to stop it.

**Got:** `status` reported `"indexing": {"status": "running_elsewhere", "holder_pid": 6642}`. `cancel` answered `{"status": "no_active_sync"}` and the build kept running. The tool description calls cancel a "no-op if nothing is running", so the answer reads as "nothing is running", which contradicts the `status` call made a moment before. The build stopped only after the PID was found with `ps` and `kill 6642` was run.

**Repro:** 1/1. Any project whose index is behind HEAD, with the companion's auto-index on: open a session, call `index(status)`, then `index(cancel)`.

**Root cause (read from code by Albert's explorer subagent, in the smoke test report):** `cancel` reads only an in-process `AbortHandle` (`active_sync_abort`, set by `IndexProject::call`). `status` reads the cross-process index lock (`index_lock::peek`). A build held by another process has no handle in this server, so `cancel` answers `no_active_sync`. The code path was verified by reading; its fit to the observed case is inferred.

**Evidence:** Albert kept `raw/A-004-cancel-vs-status.txt` (not sent).

**Re-check 2026-11-17 (server build `325a43f86`):** the `cancel` arm in `src/tools/semantic/index.rs` still reads only the in-process `active_sync_abort` handle and answers `no_active_sync` when it is empty. Confirmed by reading the code; the `running_elsewhere` case was not run. Filed as `docs/issues/archive/2026-11-17-index-cancel-answers-no-active-sync-while-another-process-holds-the-build.md`.

**Fixed:** 2026-11-17 at `7eab3a15d` (patch-id `f9c0fb70b38f`). `index(cancel)` now peeks the index lock and answers `running_elsewhere` with the holder pid when another process holds it. Issue: `docs/issues/archive/2026-11-17-index-cancel-answers-no-active-sync-while-another-process-holds-the-build.md`. Not run with a real second process; the answer builder is unit-tested.

**Verified live:** 2026-11-17 on server build `60382d8d6`: only the control (`no_active_sync` with no build running). The `running_elsewhere` answer was not observed, for lack of a second process holding the lock.

**Cost:** Two extra tool calls and a manual `kill`. An agent that trusts `no_active_sync` would tell the user the build had stopped while it was still running.

**Known?** No. Archived bugs `docs/issues/archive/2026-08-24-index-status-lock-contention-reads-as-failed.md` and `docs/issues/archive/2026-09-03-a-long-reindex-cannot-be-distinguished-from-a-wedged-one.md` added `running_elsewhere` and `holder_pid` to `status` and `build`; `cancel` was not covered. Not re-checked against the current build.

**Idea:** When the in-process handle is empty, peek the index lock and answer `{"status": "running_elsewhere", "holder_pid": N}` with a hint: this server cannot cancel it; stop PID N, or set `auto_index: false` in `.claude/codescout-companion.json`. Or let the lock carry a cancel flag that the holder polls.
