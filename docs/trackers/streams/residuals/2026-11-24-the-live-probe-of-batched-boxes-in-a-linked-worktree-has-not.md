---
kind: entry
status: open
title: 'The live probe of batched boxes in a linked worktree has not run: it needs the rebuilt binary and the installed Stop hook to agree on the batched-records path'
created: 2026-11-24
direction: box
entry_kind: residual
log:
- '2026-11-24 open created codescout:ef7129b4-315f-48f6-a643-7d5ac9b2c3e3'
source: batched boxes in a linked worktree, closing checks
status_since: 2026-11-24
---

**What is open:** the slice is proven by tests and the gate, not by a live run. The probe: make a probe worktree, run `codescout box frictions note ...` there (it must print `pending:`), let the Stop hook flush (it must commit on the worktree's branch), close the probe entry, remove the probe worktree.

**Why it waits:** it needs `./scripts/rb.sh` and `/mcp`, and the operator has not approved a rebuild. The peer session codescout-8f warned, unverified, that a new binary writes batched records to .codescout/box/state/batched while the installed Stop hook may read only .codescout/state/batched. Check the hook's path against the new binary before the rebuild, and do not rebuild until the claude-plugins branch feat/hook-box-dir-20261124 is installed.

**What closes it:** the operator approves the rebuild, the hook path is confirmed to match, the probe runs once, and its result is filed here as a measurement.
