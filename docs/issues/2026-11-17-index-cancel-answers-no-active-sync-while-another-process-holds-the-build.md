---
id: '03837215e22b4189'
kind: bug
status: fixed
title: 'BUG: index(action="cancel") answers no_active_sync while index(status) reports a build running_elsewhere'
owners:
- marius
tags:
- cluster/selector-narrower-than-its-population
- albert-feedback
- index
closed: 2026-11-17
opened: 2026-11-17
severity: low
unverified: 'The running_elsewhere answer through index(action="cancel") was not observed on a live server: no second process held the index lock. The answer builder is unit-tested and the control (no_active_sync) was seen live on build 60382d8d6.'
---

# BUG: index(action="cancel") answers no_active_sync while index(status) reports a build running_elsewhere

## Summary

`index(action="cancel")` reads only the in-process `active_sync_abort` handle. `index(action="status")` reads the cross-process index lock. A build that another process holds (for example the companion's detached `codescout index`) has no handle in this server, so `cancel` answers `{"status": "no_active_sync"}` while `status` reports `running_elsewhere` with a `holder_pid`. The build keeps running. Reported by Albert (finding A-004, batch `albert-feedback-2026-11-part2`).

## Class fit

The word "active" in `cancel` names every running index build, but the selector it uses finds only the builds that this server started. The population (all builds holding the index lock) is wider than the selector (the in-process handle), which is the trait of this class.

## Symptom (Effect)

```
index(action="status") -> "indexing": {"status": "running_elsewhere", "holder_pid": 6642}
index(action="cancel") -> {"status": "no_active_sync"}
```

The tool description calls cancel a "no-op if nothing is running", so the answer reads as "nothing is running". The build stopped only after `ps` and `kill 6642`.

## Reproduction

Albert, build `afac1bb72`, 1/1: a session whose companion hook spawned a detached `codescout index --project <project>` on an index 662 commits behind HEAD; then `index(status)` and `index(cancel)`. Not run again on build `325a43f86` (see `unverified`). The code path is unchanged there (below).

## Environment

Linux, Claude Code, the codescout repository, companion auto-index on.

## Root cause

Read on 2026-11-17 on build `325a43f86`: `src/tools/semantic/index.rs`, the `"cancel"` arm (lines 1010 to 1026) takes `ctx.agent.active_sync_abort`; with `Some(h)` it aborts, with `None` it returns `{"status": "no_active_sync"}`. It never consults the index lock (`index_lock::peek`), which `index(status)` uses.

## Evidence

- The `cancel` arm, as above.
- Albert's `raw/A-004-cancel-vs-status.txt` (not sent).
- Archived bugs `docs/issues/archive/2026-08-24-index-status-lock-contention-reads-as-failed.md` and `docs/issues/archive/2026-09-03-a-long-reindex-cannot-be-distinguished-from-a-wedged-one.md` added `running_elsewhere` and `holder_pid` to `status` and `build`; `cancel` was not covered.

## Hypotheses tried

None beyond reading the code.

## Workarounds

Find the holder PID with `index(status)` and stop it with `kill <pid>`; or set `auto_index: false` in `.claude/codescout-companion.json`.

## Resume

Fixed by `7eab3a15d`. See Fix.

## Fix

`index(action="cancel")` with no in-process handle now peeks the index lock (`index_lock::peek`). `cancel_answer_without_a_handle` (`src/tools/semantic/index.rs`) answers `{"status": "running_elsewhere", "holder_pid": N, "hint": …}` when another process holds it, and still `no_active_sync` when nobody does. The hint says that this server cannot cancel a build it did not start, and names `kill <pid>` and `auto_index: false`.

## Fix provenance

- **SHA:** `7eab3a15d` (`experiments`)
- **patch-id:** `f9c0fb70b38f234191e492a3555791fbb996d24c`

The same commit fixes eight other findings of Albert's batch; the patch-id covers all of it.

## Tests added

Three tests in `src/tools/semantic/tests.rs`: `cancel_without_a_handle_reports_a_build_another_process_holds`, `cancel_without_a_handle_and_without_a_lock_still_says_no_active_sync` and `cancel_names_a_holder_whose_pid_is_unknown`. The first and third failed against the old answer (measured 2026-11-17). The gate was green in the worktree before the rebase (`./scripts/gate.sh`: python 1842, fmt, clippy, nextest 11191 and 11289).

## Verified live

2026-11-17 on server build `60382d8d6`: only the control. With no build running anywhere, `index(action="cancel")` answers `{"status": "no_active_sync"}`, as before. The `running_elsewhere` answer was NOT observed, because no second process held the index lock.

## References

- Ledger entry `2026-11-17-index-action-cancel-answers-no-active-sync-while-index` in `docs/trackers/ledgers/albert-feedback/`.
- `src/tools/semantic/index.rs`: the `"cancel"` arm.
