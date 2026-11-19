---
kind: entry
status: open
title: The door row costs 33 to 195 ms per call on a small scratch project, so the 15 ms limit of the door-usage plan fails
created: 2026-11-19
entry_kind: measurement
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
status_since: 2026-11-19
---

**Question.** Plan 2026-11-18-door-records-usage, R7: does the usage row make `codescout call doc` more than 15 ms slower?

**Command.** Ten calls of `codescout call doc '{"action":"get","id":"[[horizon]]"}' --project <scratch>` with the installed binary (built before the branch) and ten with the branch release build, alternating, run twice; a control of three arms (old; new with an empty `usage.db`; new with `usage.db` hidden), ten calls each. 60 calls, all exit 0, every series ended with `call:doc|success|10`; the old binary wrote zero rows.

**Result.** Series 1: old median 56.0 ms, new 89.3 ms (+33.3 ms). Series 2: old 61.05 ms, new 255.85 ms (+194.8 ms). Control: old 75.6 ms, new with `usage.db` 150.8 ms, new with `usage.db` hidden 73.4 ms. So the whole gap is the row write, about +75 ms in the control, and the new binary without a database is level with the old one. One insert held the usage lock for 287 ms. The limit of 15 ms fails in every series; the sign was the same in all of them.

**What this cannot see.** One host, and the load average was 62 to 67 on 64 cores, so the absolute numbers are noisy (the spread between the two series is the evidence of it). The scratch project is small (15 files, 80 KB, an isolated catalog through `XDG_DATA_HOME` and `CODESCOUT_ALLOW_TEMP_WORKSPACE=1`). The real `usage.db` is 439 MB and was not measured: `open_db` runs a WAL pragma, `CREATE TABLE IF NOT EXISTS` and migration probes on every open, so a real database may cost more per call, not less. The writer is a new process per call, so there is no warm connection.

**What follows.** Per the plan the fix is a design decision, not a tuning: a lighter open for the door that skips the schema work, a detached or deferred writer, or a higher limit. Steps 3 to 6 of Task 4 (gate, landing, live check, bookkeeping) wait for that decision. Raw numbers and scripts: the SDD workspace of the plan (`task-4-measure-report.md`) and the scratchpad `door-cost/` of session 65d9443f.
