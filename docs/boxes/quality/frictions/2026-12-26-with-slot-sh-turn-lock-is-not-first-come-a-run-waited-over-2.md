---
kind: entry
status: fixed-verified
title: 'with-slot.sh turn lock is not first-come: a run waited over 2 h while later builds took the turn (CODESCOUT_GATE_ONE_BUILD)'
closed: 2026-12-26
created: 2026-12-26
entry_kind: friction
log:
- '2026-12-26 inbox created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
- '2026-12-26 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-26
---

Measured 2026-12-26 from `.worktrees/release-launcher` while several worktrees built: three runs were refused after 1800 s, and a later one with `CODESCOUT_GATE_POOL_WAIT_S=7200` waited about 100 min. The refusal says only "Run again when it ends", and a run that started later can take the turn first. Putting build, test, mutation and clippy into one `with-slot.sh` lease (`bash script.sh`) avoids one queue per step.

**Second case, same day:** a run from `.worktrees/box-json-signals` waited from 14:38 to after 16:06 with the default poll of 10 s, while builds that started later took the turn. Cause: `gate_turn_take` in `scripts/slot-pool.sh` sleeps `CODESCOUT_GATE_POOL_POLL_S` between tries, so a free turn goes to whoever polls first. The waiting line also names only the first holder it saw, for the whole wait.

**Fix (proposal):** one ticket per waiter (a file with its start time), only the oldest live ticket may take the turn, and the holder is printed again when it changes.

**Promoted from:** scratch box of session 097928bc-cddd-4b86-94ea-4b1edcde9ae7, entry 2026-12-26-with-slot-sh-turn-lock-is-not-first-come-a-run-waited-over-2

## Now

Fixed in `4a132f2d6` and `c705942aa` (merged into `experiments` at `a901cae7d`).

- `gate_turn_take` in `scripts/slot-pool.sh` now uses a flock-backed FIFO ticket queue (`<pool>/turn-queue/<epoch_ns>-<pid>.ticket`, atomically locked via `.tmp` before `mv`) with an uncontended fast path + post-acquire re-check, dead-ticket and stale-`.tmp` pruning, heartbeat `touch` + `CODESCOUT_GATE_TURN_STALE_S` (default 35 s) skip-without-unlink for `SIGSTOP`ped waiters, capped 10 s queued poll step, caller trap & `$?` preservation, and explicit queue-position / holder-change reporting.
- Also hardened `sccache_server_start` to close `SLOT_FD` and `GATE_TURN_FD` in its spawn subshell so a new `sccache` daemon cannot hold the turn or slot lock.
- Verified: `bash tests/gate-slot.sh` (`943/943`, including new sections `AO4`–`AO9`), `bash tests/rb-guard.sh` (`117/117`), `bash tests/mutation-probe.sh` (`104/104`), `bash -n` clean.
