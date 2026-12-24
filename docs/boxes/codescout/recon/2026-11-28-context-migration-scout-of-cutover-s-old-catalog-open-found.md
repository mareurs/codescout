---
kind: entry
status: done
title: 'context-migration: scout of cutover''s old-catalog open found the report dir and an existing snapshot helper'
closed: 2026-12-24
created: 2026-11-28
entry_kind: win
log:
- '2026-11-28 open created codescout:40498f2c-8ae8-4082-a694-c2a3a999eabd'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the fix for the side-file refusal (2026-11-25-apply-refuses-on-the-presence-of-the-old-catalog-side-files) needed a snapshot read. The scout found two facts the plan did not name: `Loaded.old_db` also names the report directory (`export_run` writes reports to `old_db.parent()`), and `librarian::catalog::snapshot_catalog` already does `VACUUM INTO`, with its WAL rationale documented.

**What I did:** kept `old_db` as the live path and held the snapshot in a separate `OldSnapshot` value; reused `snapshot_catalog` instead of a second snapshot method; moved the `held` predicate from derive_shadow into old_catalog (`held_open`) so both commands share one rule. Fix 4c81a3e0c.

**Worth keeping:** without the scout, swapping `old_db` for the snapshot path would have written the export reports into a temporary directory that is deleted at the end of the run, and a second VACUUM INTO helper would have been written beside the documented one.

## Closed

The work it describes has ended. Fix landed. (commit 4c81a3e0c)
