---
kind: entry
status: open
title: apply cannot run while any codescout server is open, and 30 servers hold the old catalog
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
status_since: 2026-11-25
---

**What happened:** `codescout trackers apply` of a record-bearing tracker exits 2 with "a -wal or -shm file, or a -journal file that is not empty, lies beside the old catalog ... Stop every codescout process, run sqlite3 <old catalog file> 'PRAGMA wal_checkpoint(TRUNCATE)'". The check is `side_files_present` in `src/librarian/derived/old_catalog.rs`: it tests that a side file exists.

**Evidence:** the old catalog is `~/.local/share/librarian/catalog.db` (`resolve_old_catalog`: `--old-db`, then `LIBRARIAN_DB`, then `<data dir>/librarian/catalog.db`), with a live `-wal` (7 MB, written minutes ago) and `-shm`. `lsof` shows 30 `codescout start` MCP servers that hold it open: one per Claude Code or Codex session of the operator, in this repository and in five other projects. My first diagnosis named `.codescout/embeddings/project.db` and was wrong: I moved its stale side files away and the refusal did not change (its checksum did not change; I put the side files back).

**Cost:** every record-bearing migration (about 28 trackers) waits for a window in which no session runs. "Stop every codescout process" means every session of the operator loses its codescout tools, including the session that runs the migration, so the agent cannot do it. The 0-record trackers go through `doc(move)` and are not blocked.

**Wanted:** the migration must not need an empty machine. Read the old catalog through a read-only snapshot (`VACUUM INTO` or the backup API), or take the catalog-only facts from the cutover export and make the old catalog optional once the export is committed.
