---
kind: entry
status: open
title: The door's checkpoint shows one slow call in about 400, 200 to 520 ms, and its cause is not isolated
created: 2026-11-19
direction: code-mode
entry_kind: residual
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: src/usage/db.rs door_checkpoint_if_wal_large
status_since: 2026-11-19
---

**What is open.** With the bounded checkpoint (one synced `wal_checkpoint(TRUNCATE)` when `usage.db-wal` passes 4 MiB, about every 230 door rows) the door stays flat over 5000 calls (median 39.4 against 39.4 ms for the old door), but the checkpoint calls are bimodal: 8 to 12 of 21 cost +15 to +45 ms (about 60 ms) and 9 to 13 of 21 cost 220 to 520 ms (median 265 ms, one 892 ms with the earlier version), about 1 call in 400 to 550. Block medians and p90 hide it. The cause was not isolated; the likeliest is a synced fsync on btrfs under load (the host load was 12 to 35). It does not break the plan's limit (a ratio of medians and a lock-holder bound), but a script that makes thousands of door calls sees a stall every few hundred calls.

**What would close it.** `strace -f -T -e trace=fsync,fdatasync,pwrite64` of the slow calls only (record every call, keep the trace of calls above 150 ms), on an idle host and on another file system (ext4, tmpfs for the control); if it is the fsync of the database after the backfill, consider checkpointing past a larger limit (fewer, bigger checkpoints) or `PASSIVE` plus a deferred truncate. Evidence: `docs/research/2026-11-19-door-usage-measurement-3-the-lean-write-and-the-bounded-log.md` (waves 3b and 3c).
