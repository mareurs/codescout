---
kind: entry
status: done
title: '`cutover plan` refuses on a machine with several codescout sessions: the old catalog has a -wal and a -shm, and the skill says to stop every codescout process'
closed: 2026-11-28
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:49e636cc-40a1-4734-b0a8-38417b41be6c'
- '2026-11-28 open -> done codescout:40498f2c-8ae8-4082-a694-c2a3a999eabd'
status_since: 2026-11-28
---

**What happened (measured 2026-11-25 in claude-plugins, before the move of `prompt-hamsa-audit-log`):** `codescout cutover plan` exited 2 with "The cutover did not run: a -wal or -shm file, or a -journal file that is not empty, lies beside the old catalog. Another process holds it open, or one stopped without closing it. Stop every codescout process, run sqlite3 <old catalog file> 'PRAGMA wal_checkpoint(TRUNCATE)', and run this again."

**Facts read:** the old catalog is `~/.local/share/librarian/catalog.db` (553250816 bytes). Beside it lie `catalog.db-wal` (7193552 bytes) and `catalog.db-shm` (32768 bytes). `pgrep -af codescout` listed at least eight `codescout start` processes (other sessions, one of them in a codescout worktree) and three `codescout mux` processes. The session that runs the migration is itself a codescout MCP client.

**Not known:** which of these processes hold the catalog open (no `lsof` run), and whether `PRAGMA wal_checkpoint(TRUNCATE)` succeeds while other sessions are alive. I did not run it: it would act on a catalog that other sessions use.

**Expected:** the skill (Step 0.3) gives a path that works on a machine where several sessions always run, or the binary checkpoints the WAL itself and names the processes that block it.

**Effect:** the move of any tracker that holds catalog-only facts (augmentation params, links, events) stops at `cutover plan`. The skill says to show the reason and stop for the user.

**To see it:** run `codescout cutover plan` in any repository on this machine while another codescout session is open.

## Closed

Same refusal as 2026-11-25-apply-refuses-on-the-presence-of-the-old-catalog-side-files, fixed by 4c81a3e0c (patch-id de213e919ef5b6853096ec88f10be96ab5a973a2): a catalog a server holds open is read through a VACUUM INTO snapshot. Verified 2026-11-28: `codescout cutover plan` exits 0 with 17 `codescout start` servers holding the catalog. Not done here: Step 0.3 of the migrating-trackers skill (claude-plugins) still says a -wal or -shm message needs every codescout process stopped.
