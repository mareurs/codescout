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

**Promoted from:** scratch box of session 097928bc-cddd-4b86-94ea-4b1edcde9ae7, entry 2026-12-26-with-slot-sh-turn-lock-is-not-first-come-a-run-waited-over-2
