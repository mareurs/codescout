---
kind: entry
status: open
title: The lean door write's integrity after an OS crash is reasoned from the SQLite source, not tested
created: 2026-11-19
direction: code-mode
entry_kind: residual
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: src/usage/db.rs open_db_door
status_since: 2026-11-19
---

**What is open.** The door writes its row with `synchronous = NORMAL` when `usage.db-wal` exists and is not empty at open and `OFF` otherwise, never checkpoints at close or by size automatically, and runs one synced truncating checkpoint when the log passes 4 MiB (`open_db_door`, `door_checkpoint_if_wal_large`, `record_call`). Accepted costs (rulings R10 to R13 of the plan): after an OS crash the door rows written after the server's last synced commit may be lost; SQLite does not promise integrity with a sync mode below `FULL` after an OS crash. The integrity story (a restarted log header is synced only under `NORMAL`; salted cumulative checksums stop recovery at the first torn frame) was read in the bundled `sqlite3.c`, and a process kill was tested (SIGKILLed doors left no partial rows, `integrity_check` ok), but no power loss or kernel crash was. Three windows are accepted and not measured: a door that opens against an empty log picks `OFF`, and a writer's 1000-page write during the door's 250 ms lock wait can trigger a passive checkpoint after which the door's INSERT restarts the log with an unsynced header; while a reader pins an old snapshot the log grows past 4 MiB because the zero-timeout checkpoint cannot truncate it (5.7 MB to about 31 MB over 300 doors in the measurement); a symlinked `usage.db` has its log beside the target (handled by the connection's own path, tested).

**What would close it.** A crash test that drops unsynced writes (a fault-injecting file system or an `LD_PRELOAD` that discards writes after the last `fsync`, then `PRAGMA integrity_check` and a row count against the server's synced rows), run against a log with server frames and door frames interleaved; or a decision to use `NORMAL` always and accept the two extra fsyncs when the log file is created. Evidence: `docs/research/2026-11-19-door-usage-measurement-3-the-lean-write-and-the-bounded-log.md`; the plan `docs/superpowers/plans/2026-11-18-door-records-usage.md` (R10 to R13).
