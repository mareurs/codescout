---
kind: entry
status: done
title: 'The door row costs fsync, not the open: five fsyncs per call when the door is the last connection, and the server is not a connection that stays'
closed: 2026-11-21
created: 2026-11-19
entry_kind: measurement
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-21 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
status_since: 2026-11-21
---

**Question.** Where does the cost of the door's usage row go, how does it scale on a real-size database and on slow or busy hosts, and what limit is sound? (Follows [[2026-11-19-the-door-row-costs-33-to-195-ms-per-call-on-a-small-scratch]].)

**Method.** Branch tip `f4f4befab` (heavy), the pre-change binary (old) and a throwaway prototype in a separate worktree (light open; lean write). Interleaved arms, n = 20 per arm, load average recorded per series, strace of the real binary plus a statement replay in python sqlite3, a `.backup` copy of the 441 MB `usage.db` (the source was only read), `taskset` core sharing with CPU hogs, a `dd` writer on the same file system, `/dev/shm`, synthetic lock holders, and 8 and 32 doors at once. Full report: `docs/research/2026-11-19-door-usage-measurement-2-where-the-cost-goes.md`; the raw series are not kept.

**Result.**
- The cost is fsync. `open_db` with its probes, index checks, backfill gate and sweep is about 0.6 ms in the replay, and on `/dev/shm` the heavy door is level with the old one (35.5 vs 35.2 ms). A light open alone saves nothing: it has the same five fsyncs.
- With no other connection on `usage.db` the door is the last connection: WAL header sync, directory sync, commit sync, then WAL sync and db sync at close. About 48 ms for the INSERT (WAL creation and first commit) and 21 ms for the checkpoint at close. Ratio to the old door 1.6 to 2.2 on an idle host, 1.66 to 3.1 with a `dd` writer on the disk, 1.13 to 1.25 at 1/8 of a core (the old door is 7 to 10 times slower there and the fsync cost does not scale with the CPU).
- With a connection that stays open and has the WAL, the door pays one commit fsync: +8 to +22 ms, ratio 1.1 to 1.6. The server does NOT keep such a connection: `UsageRecorder::write_content` calls `db::open_db` per write (src/usage/mod.rs:311) and drops it, so the no-connection case is the usual one. Checked at that one site; a connection kept open elsewhere (the dashboard, the LSP manager) was not searched for.
- Lean write (open, 250 ms busy timeout, INSERT only, `synchronous=OFF`, no checkpoint on close): 0.97 to 1.06 times the old door in the 8 series without a lock holder; 32 doors at once: 80 ms against 155 ms for old and 414 ms for heavy; 0 rows lost without a lock holder. `synchronous=NORMAL` with no checkpoint at close is safe against corruption but met the ratio only with a connection that stays open (0.96 to 1.14) and not without one (1.4 to 2.5).
- A lock holder dominates everything: a writer that holds the write lock for 1 s delays every door call by about 1 s; at 5 s the door waits its whole 5 s busy timeout and drops 2 to 4 of 10 rows. The live database already behaves like this: `usage-lock-holds.log` has 1571 inserts of 250 ms or more (p50 833 ms, p90 3349 ms, max 21 s; 175 to 185 per day since 2026-11-18). A 250 ms busy timeout bounds the delay and loses rows (2 to 15 of 20 under an adversarial writer).
- First call after a build-fingerprint flip on 441 MB: +0.3 s, or +2.7 s with the indexes missing.
- A light open on an older schema: the INSERT fails, the door warns on stderr, stdout and exit code are unchanged, the row is dropped.

**Proposed limit (not yet adopted).** Median added by the row at most max(+10 ms, +25 % of the old door's median on the same machine), measured with and without a connection that stays open; added latency under a lock holder at most the 250 ms busy timeout plus 100 ms; stdout and exit code identical in every call.

**What this cannot see.** One noisy btrfs host (load 24 to 150); identical code differed by 14 % between runs, so ratios under about 1.15 are not distinguishable. A copy of the database, not the live file. Slowness emulated by core sharing and a disk writer, not a slow machine, no frequency scaling. `synchronous=OFF` and `NO_CKPT_ON_CLOSE` behaviour after an OS crash, and a leftover `-wal` read by a tool that copies only `usage.db`, are reasoned from the SQLite documentation, not tested. A detached writer is reasoning from a python `Popen` spawn cost (0.3 ms), not a Rust measurement.

**Closed 2026-11-21:** the lean write this measurement led to is built: `open_db_door`, a checkpoint when the log passes `DOOR_WAL_CHECKPOINT_BYTES` (4 MiB) and `wal_autocheckpoint = 0` (read in `src/usage/db.rs` on 2026-11-21). The next measurement used the limit proposed here as its criterion: [[2026-11-19-the-lean-door-write-meets-the-ratio-limit-in-every-condition]]. The two points this entry left as reasoned and not tested have their own entries: [[2026-11-19-the-lean-door-write-s-integrity-after-an-os-crash-is]] and [[2026-11-19-the-door-s-checkpoint-shows-one-slow-call-in-about-400-200]].
