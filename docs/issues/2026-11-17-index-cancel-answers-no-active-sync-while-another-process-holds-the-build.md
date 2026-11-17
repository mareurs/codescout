---
id: '03837215e22b4189'
kind: bug
status: open
title: 'BUG: index(action="cancel") answers no_active_sync while index(status) reports a build running_elsewhere'
owners:
- marius
tags:
- cluster/selector-narrower-than-its-population
- albert-feedback
- index
opened: 2026-11-17
severity: low
unverified: 'The running_elsewhere case was not run on build 325a43f86: no build was held by another process. The cancel branch was read in the code (src/tools/semantic/index.rs), and Albert''s original run on afac1bb72 is the only run.'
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

When the in-process handle is empty, peek the lock and answer `{"status": "running_elsewhere", "holder_pid": N}` with a hint that this server cannot cancel it. Or let the lock carry a cancel flag that the holder polls. Add a test with a lock held by a second process.

## References

- Ledger entry `2026-11-17-index-action-cancel-answers-no-active-sync-while-index` in `docs/trackers/ledgers/albert-feedback/`.
- `src/tools/semantic/index.rs`: the `"cancel"` arm.
