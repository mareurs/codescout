---
kind: entry
status: inbox
title: mutation-probe.sh run from a linked worktree leaves its slot tree beside it after git worktree remove
created: 2026-12-27
entry_kind: friction
log:
- '2026-12-27 inbox created codescout:7ad436d6-1b19-415e-9dc8-5b34b7b0d57f'
severity: low
status_since: 2026-12-27
---

**What happens:** the probe keeps its slots in `<root>.worktrees`. Run from `.worktrees/<name>`, that is `.worktrees/<name>.worktrees/mutation-slot-0`. `git worktree remove .worktrees/<name>` leaves the slot registered as a worktree and its lock file on disk, and no later probe comes back to that pool to tend it.

**Seen:** 2026-12-27, after 6 probes from one branch worktree. Cleanup took three calls: `git worktree remove --force` of the slot, then `rm` of the lock, then `rmdir`.

**Proposal:** a probe from a linked worktree uses the pool of the main checkout, or prints the one cleanup command at its end.
