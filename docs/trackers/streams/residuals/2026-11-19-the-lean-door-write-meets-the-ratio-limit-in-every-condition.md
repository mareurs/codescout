---
kind: entry
status: done
title: The lean door write meets the ratio limit in every condition measured, and a bounded checkpoint keeps its log from growing
closed: 2026-11-21
created: 2026-11-19
entry_kind: measurement
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-21 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
status_since: 2026-11-21
---

**Question.** Does the door's lean write (decided after [[2026-11-19-the-door-row-costs-fsync-not-the-open-five-fsyncs-per-call]]) meet the limit: median added by the row at most max(+10 ms, +25 % of the old door's median on the same machine), added latency under a lock holder at most 250 ms + 100 ms, stdout and exit code identical?

**What was built.** `open_db_door` (open without the create flag, 250 ms busy timeout, `wal_autocheckpoint = 0`, no checkpoint at close; `NORMAL` sync when the log exists and is not empty, `OFF` otherwise), one shared INSERT, no schema work and no sweep; after the INSERT, when the log is over 4 MiB, one `synchronous = FULL` `wal_checkpoint(TRUNCATE)` with a zero busy timeout. The door writes into the database of its lock root (the server's rule).

**Method.** Release builds of three tips, interleaved arms in rotating order, n = 20 per arm per condition, load average recorded; python stand-in for the server; scratch projects; a `.backup` copy of the 441 MB `usage.db` (the source was only read). Report: `docs/research/2026-11-19-door-usage-measurement-3-the-lean-write-and-the-bounded-log.md` (waves 3, 3b, 3c); the raw series are not kept.

**Results.**
- Wave 3 (first lean version, no bounded checkpoint): ratio 1.00 to 1.06 in idle, 441 MB, 1/2 and 1/8 core and `dd`-loaded series; the lock-holder bound held (slowest call old + 253 ms); 8 and 32 doors at once equal to old within 5 %; `integrity_check` ok; SIGKILLed doors left no partial rows. Defect: with no connection open each door left about 18 KB of log and nothing checkpointed it, so 2000 doors left 36 MB (door 40 -> 55 ms) and 5000 doors left 90 MB (door 1.85 times the old one); the ratio limit was crossed after about 1100 to 1250 consecutive doors.
- Wave 3b (bounded checkpoint): 5000 doors, log at most 4 194 192 bytes, 21 checkpoints, door 39.5 ms against 38.6 ms old in the last block; flat and under the limit in 20 of 20 blocks.
- Wave 3c (final tip: zero busy timeout on the checkpoint, sync mode follows the log, root by lock root): 5000 doors, 20 of 20 blocks pass (last block 39.5 / 38.8 / 40.5 ms for lean / old / previous lean); mixed series with a server stand-in every 5th door: 38.5 / 39.3 ms median for lean / old, 1000 of 1000 rows; 441 MB copy: 38.8 ms against 38.7 ms old, log at most 4.19 MB; lock holder: slowest call old + 258 ms (bound 350 ms), 75 rows written and 225 reported lost on stderr; a sub-project writes into its own database, the previous tip wrote it into the root's.
- Reader check (a read transaction held open, log past 4 MiB at start): the previous tip paid +254 ms on all 300 calls and a 20 ms writer got 'database is locked' on 3639 of 4677 attempts; the final tip had no call slower than old + 250 ms (max 60 ms) and the writer saw 2 and 3 of about 934. While a reader pins its snapshot the log still grows (5.7 MB to about 31 MB over 300 doors): the checkpoint cannot truncate it.
- The `NORMAL` sync adds no visible cost (calls right after a checkpoint: median 38.0 ms against 39.4 ms for the others); a door call over a non-empty log does no commit fsync (strace: 0).
- Rows lost: under a lock held for 1 s or 5 s the door drops 5 to 11 of 20 rows and reports each on stderr; it leaves no line in `usage-dropped-rows.log` (bug file `2026-11-22-a-dropped-door-row-leaves-no-line-in-usage-dropped-rows-log`).

**What this cannot see.** One noisy btrfs host (load 12 to 35 in the long series; identical code differed by 14 % between runs). The checkpoint spike is unchanged and unexplained: about 1 call in 400 takes 200 to 520 ms (bimodal, 60 ms and 250 ms), p90 and block medians hide it. The server was a python stand-in, not the real one; no long reader run was tested; no power loss or kernel crash was possible, so the `OFF` and `NORMAL` integrity story is reasoned from the SQLite source, not tested; the window in which a door opens against an empty log and a 1000-page write by another process triggers a passive checkpoint before the door's INSERT restarts the log unsynced is accepted and not measured.

**Closed 2026-11-21:** the measurement is complete, so it is filed as done. Its open points are tracked apart: [[2026-11-19-the-door-s-checkpoint-shows-one-slow-call-in-about-400-200]] (the slow checkpoint call), [[2026-11-19-the-lean-door-write-s-integrity-after-an-os-crash-is]] (integrity after an OS crash) and the bug file `docs/trackers/ledgers/bugs/2026-11-22-a-dropped-door-row-leaves-no-line-in-usage-dropped-rows-log.md` (a dropped row leaves no line in the log).
