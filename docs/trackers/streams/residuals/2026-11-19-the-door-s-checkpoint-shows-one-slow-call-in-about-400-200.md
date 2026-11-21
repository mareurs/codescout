---
kind: entry
status: done
title: The door's checkpoint shows one slow call in about 400, 200 to 520 ms, and its cause is not isolated
closed: 2026-11-21
created: 2026-11-19
direction: code-mode
entry_kind: residual
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-21 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: src/usage/db.rs door_checkpoint_if_wal_large
status_since: 2026-11-21
---

**What is open.** With the bounded checkpoint (one synced `wal_checkpoint(TRUNCATE)` when `usage.db-wal` passes 4 MiB, about every 230 door rows) the door stays flat over 5000 calls (median 39.4 against 39.4 ms for the old door), but the checkpoint calls are bimodal: 8 to 12 of 21 cost +15 to +45 ms (about 60 ms) and 9 to 13 of 21 cost 220 to 520 ms (median 265 ms, one 892 ms with the earlier version), about 1 call in 400 to 550. Block medians and p90 hide it. The cause was not isolated; the likeliest is a synced fsync on btrfs under load (the host load was 12 to 35). It does not break the plan's limit (a ratio of medians and a lock-holder bound), but a script that makes thousands of door calls sees a stall every few hundred calls.

**What would close it.** `strace -f -T -e trace=fsync,fdatasync,pwrite64` of the slow calls only (record every call, keep the trace of calls above 150 ms), on an idle host and on another file system (ext4, tmpfs for the control); if it is the fsync of the database after the backfill, consider checkpointing past a larger limit (fewer, bigger checkpoints) or `PASSIVE` plus a deferred truncate. Evidence: `docs/research/2026-11-19-door-usage-measurement-3-the-lean-write-and-the-bounded-log.md` (waves 3b and 3c).

**Closed 2026-11-21 (the session ran the experiment of 'What would close it'):** `docs/research/2026-11-21-door-checkpoint-cost-under-strace.md`. 1200 door calls on btrfs and 1200 on tmpfs, each under `strace -T` on the sync syscalls. **Explained:** a checkpoint call costs its fsyncs, +16 to +44 ms over the median on btrfs, once per 234 to 235 calls (about 0.1 to 0.2 ms per call on average); on tmpfs, where fsync costs 0.01 ms, four of five checkpoint calls cost the median. **Not explained:** the stall of 200 to 520 ms did not reproduce. No call of 1200 on btrfs was more than 44 ms above the median; at 1 in 400, three stalls were expected, so zero has a probability of about 5 %. The four slow calls seen (tmpfs only) lie in one window of ten calls and have no traced syscall over 1.7 ms: a short slowdown of the host. **Limits:** the load was not recorded during the run (10.0 read right after, against 12 to 35 in the first measurement), one run per file system, an empty database, and `strace` adds a fixed cost. **Reopen when** a stall of 200 ms or more is seen again: record the load average and an `strace -T` of that call. The cause of the rare stall stays unknown.
