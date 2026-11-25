---
kind: entry
status: open
title: apply refuses on the presence of the old catalog side files, and the remedy cannot be done from a session
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
status_since: 2026-11-25
---

**What happened:** `codescout trackers apply` of a record-bearing tracker exits 2 with "a -wal or -shm file, or a -journal file that is not empty, lies beside the old catalog ... Stop every codescout process, run sqlite3 <old catalog file> 'PRAGMA wal_checkpoint(TRUNCATE)'". The check is `side_files_present` in `src/librarian/derived/old_catalog.rs`: it tests that the file exists, not that a process holds a lock.

**Evidence:** `.codescout/embeddings/project.db` (last written 2026-05-13) has `project.db-shm` (32768 bytes, 2026-11-11) and `project.db-wal` (0 bytes, 2026-11-01). I did not verify whether a process holds them open. The session itself runs a codescout MCP server, so "stop every codescout process" is not a step the agent can take.

**Cost:** every record-bearing migration (about 28 trackers) is blocked until the operator runs the checkpoint. The 0-record trackers go through `doc(move)` and are not blocked.

**Wanted:** refuse only when the `-wal` is not empty or a lock is held, or open the old catalog read-only and immutable, so that a stale empty side file does not stop the work.
