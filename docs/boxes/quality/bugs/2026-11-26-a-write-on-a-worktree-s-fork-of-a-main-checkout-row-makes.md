---
kind: entry
status: superseded
title: A write on a worktree's fork of a main-checkout row makes the shadow row without the temp-directory guard
anchors:
- src/librarian/tools/old_row.rs#ensure_old_row sha256:33b0f8355d29730297768cddb40e6a37f3c2ab7df519e00278cb7581d72ea734
closed: 2026-12-04
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-04 open -> superseded codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-12-04
---

## Summary
`ensure_old_row` runs `guard_temp_workspace_write` only in its case 3 (a new row). Its case 2 (a linked worktree whose main checkout holds a row at the same path) forks a shadow row through `worktree::resolve_write_target` without that guard. The old create arm guarded every create by the base directory. After E7c-1 Task 6 removed that arm, a create in a temp-directory linked worktree whose main checkout has a row at the path inserts a shadow row into the real catalog unguarded. The case is rare. Found by the Opus review of Task 6 (minor 2).

## Symptom
A create from a linked worktree under the system temp directory, with a row for the same relative path in the main checkout, writes a shadow row into the catalog that `guard_temp_workspace_write` would have refused.

## Reproduction
Not run. Read from code: src/librarian/tools/old_row.rs `ensure_old_row` (case 2 reaches `resolve_write_target`, the guard call sits after it, in case 3).

## Root cause
The guard was placed where the old arm's rule moved to (the insert of a new row) and the fork branch returns before it.

## Evidence
`ensure_old_row` doc: "3. Otherwise `guard_temp_workspace_write` first"; cases 1 and 2 return earlier.

## Fix
Call the guard before the case 2 fork too, or move it above the three cases when the row to write is not already at the session's path. Pin with a test next to `create_refuses_temp_workspace_into_real_catalog`.

## Tests added
None.

## Resume
Decide with E7d, which rewrites the row upkeep: the guard may belong in the one place that inserts any row.

## Closed

The write it described, a temp-write guard and a live ensure_old_row, is gone: E8-2 (68147066f, merged as 6f0d4e8b1) deleted the temp guard, and reindex writes no old-catalog row.
