---
kind: entry
status: inbox
title: 'with-slot.sh turn lock is not first-come: a run waited over 2 h while later builds took the turn (CODESCOUT_GATE_ONE_BUILD)'
created: 2026-12-26
entry_kind: friction
log:
- '2026-12-26 inbox created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
severity: med
status_since: 2026-12-26
---

Measured 2026-12-26 from `.worktrees/release-launcher` while several worktrees built: three runs were refused after 1800 s, and a later one with `CODESCOUT_GATE_POOL_WAIT_S=7200` waited about 100 min. The refusal says only "Run again when it ends", and a run that started later can take the turn first. Putting build, test, mutation and clippy into one `with-slot.sh` lease (`bash script.sh`) avoids one queue per step.

**Second case, same day:** a run from `.worktrees/box-json-signals` waited from 14:38 to after 16:06 with the default poll of 10 s, while builds that started later took the turn. Cause: `gate_turn_take` in `scripts/slot-pool.sh` sleeps `CODESCOUT_GATE_POOL_POLL_S` between tries, so a free turn goes to whoever polls first. The waiting line also names only the first holder it saw, for the whole wait.

**Fix (proposal):** one ticket per waiter (a file with its start time), only the oldest live ticket may take the turn, and the holder is printed again when it changes.

**Promoted from:** scratch box of session 097928bc-cddd-4b86-94ea-4b1edcde9ae7, entry 2026-12-26-with-slot-sh-turn-lock-is-not-first-come-a-run-waited-over-2
