---
kind: entry
status: done
title: 'bg pipe side files: landed in f9316736a, live SIGKILL run and worktree removal left'
closed: 2026-12-30
created: 2026-12-18
entry_kind: residual
log:
- '2026-12-18 open created codescout:83373140-65e2-44d4-93d2-a4118af51a70'
- '2026-12-30 open -> done codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
status_since: 2026-12-30
---

Bug 2026-12-14-a-server-killed-while-a-background-pipe-runs-leaves-its: fix f9316736a merged in e192323bd on experiments (not pushed). Gate green on the branch tip (FMT, CLIPPY, LEAN, DEFAULT all 0; 3465 Python tests).
Left: (1) a live run: start a background `... | grep -m1 never`, SIGKILL a throwaway codescout server, wait RECORD_MAX_AGE or age the files by hand, start a server, check codescout-unfiltered-* is gone; then discharge `unverified` with CLEARED and close the entry fixed. (2) the second fix of the entry's Also paragraph (kill the process group, not the pid) is not done. (3) remove .worktrees/bg-side-files and branch fix/bg-side-file-sweep with the worktree-remove script. (4) the doc docs/superpowers/specs/2026-10-31-background-log-reaper-design.md still shows an anchor warning for JobRecord (drift not mine); not reaffirmed.
Also: the 2026-11-24 shared-tracker advisory entry now records that file-provenance.py takes 32 s, so the advisory needs a cached index first.

**Promoted from:** scratch box of session 966ccd7c-c443-48a4-8f56-f284200a07d6, entry 2026-12-17-bg-pipe-side-files-landed-in-f9316736a-live-sigkill-run-and (moved by the root view of session 7a05134e-577a-4158-9663-f8a22cba03d2)

## Closed

All four points are settled: the bug entry records the live check of 2026-12-17 and says that the process-group kill is not needed for its leak; the worktree and the branch are gone; every anchor of the log reaper spec is fresh.
