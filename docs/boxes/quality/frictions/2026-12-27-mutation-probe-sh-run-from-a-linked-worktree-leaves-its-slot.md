---
kind: entry
status: fixed-verified
title: mutation-probe.sh run from a linked worktree leaves its slot tree beside it after git worktree remove
closed: 2026-12-27
created: 2026-12-27
entry_kind: friction
log:
- '2026-12-27 inbox created codescout:7ad436d6-1b19-415e-9dc8-5b34b7b0d57f'
- '2026-12-27 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-27
---

**What happens:** the probe keeps its slots in `<root>.worktrees`. Run from `.worktrees/<name>`, that is `.worktrees/<name>.worktrees/mutation-slot-0`. `git worktree remove .worktrees/<name>` leaves the slot registered as a worktree and its lock file on disk, and no later probe comes back to that pool to tend it.

**Seen:** 2026-12-27, after 6 probes from one branch worktree. Cleanup took three calls: `git worktree remove --force` of the slot, then `rm` of the lock, then `rmdir`.

**Proposal:** a probe from a linked worktree uses the pool of the main checkout, or prints the one cleanup command at its end.

## Fixed (2026-12-27)

Merged in `b46faafb1` (`f0231db15`, `411ee5836`): `scripts/mutation-probe.sh` now resolves the pool root via `resolve_pool_root` (`--git-common-dir` / `--git-dir` canonicalized with `pwd -P`) so runs from a linked worktree share the main checkout's `<main>.worktrees` pool while still resetting slots to and copying edits from the caller worktree (`$ROOT`), and fail cleanly if `checkout --detach --force` cannot reset a reused slot. Verified live on `experiments`: `bash tests/mutation-probe.sh` (`144 passed, 0 failed`, covering linked worktrees, reused slots, concurrency with main, bare repos, stale `index.lock`, and paths with spaces).
