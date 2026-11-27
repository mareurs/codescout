---
kind: entry
status: done
title: 'The live probe of batched boxes in a linked worktree has not run: it needs the rebuilt binary and the installed Stop hook to agree on the batched-records path'
closed: 2026-11-27
created: 2026-11-24
direction: box
entry_kind: residual
log:
- '2026-11-24 open created codescout:ef7129b4-315f-48f6-a643-7d5ac9b2c3e3'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: batched boxes in a linked worktree, closing checks
status_since: 2026-11-27
---

**What is open:** the slice is proven by tests and the gate, not by a live run. The probe: make a probe worktree, run `codescout box frictions note ...` there (it must print `pending:`), let the Stop hook flush (it must commit on the worktree's branch), close the probe entry, remove the probe worktree.

**Why it waits:** it needs `./scripts/rb.sh` and `/mcp`, and the operator has not approved a rebuild. The peer session codescout-8f warned, unverified, that a new binary writes batched records to .codescout/box/state/batched while the installed Stop hook may read only .codescout/state/batched. Check the hook's path against the new binary before the rebuild, and do not rebuild until the claude-plugins branch feat/hook-box-dir-20261124 is installed.

**What closes it:** the operator approves the rebuild, the hook path is confirmed to match, the probe runs once, and its result is filed here as a measurement.

## Closed

Probe run 2026-11-27, binary of 23:16 (codescout 0.15.0, rebuilt and /mcp done by the operator), companion hook 1.23.13. Path check first: the source and the installed hook both read BATCHED_DIRS = [.codescout/box/state/batched, .codescout/state/batched], and feat/hook-box-dir-20261124 is on claude-plugins main. Then: in a probe worktree off experiments, `codescout box frictions note ...` printed `pending: committed at the end of the turn`, the record sat in the worktree's own .codescout/box/state/batched/<session>.jsonl, and at the end of the turn the Stop hook committed `3259a400d docs(trackers): box flush: 1 entries in frictions` on the probe branch (experiments did not move). The probe worktree and branch are removed. The warning of codescout-8f (the binary writes box/state/batched, the hook reads only state/batched) does not hold for hook 1.23.13.
