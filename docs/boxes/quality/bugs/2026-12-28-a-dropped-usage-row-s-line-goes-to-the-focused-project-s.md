---
kind: entry
status: fixed
title: A dropped usage row's line goes to the focused project's folder, not beside the database that lost the row
anchors:
- src/usage/mod.rs#UsageRecorder/note_dropped_row sha256:15daeca6eae450cd2c7f3a72294463d60c77ece3a03ce4011a4668b7a00f68d0
closed: 2026-12-28
created: 2026-12-28
entry_kind: bug
log:
- '2026-12-28 open created codescout:b55c6048-2ec7-4f6a-9c9e-57abe1b21fc6'
- '2026-12-28 open -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-28
---

## Summary

When the server cannot write a `tool_calls` row, it leaves a line in `usage-dropped-rows.log`. That line goes under the focused project's root. The row itself would have gone to another database in two cases: the focused project is a linked worktree, or the call carries a workspace pin. A reader of a `usage.db` who looks beside it for dropped rows finds nothing, and takes its counts as complete.

## Symptom

No line in `<database root>/.codescout/usage-dropped-rows.log`. The line is in another folder, or nowhere when that folder has no `.codescout/`.

## Reproduction

Read from the code at `98ea0f55d`; not run.

1. Focus a linked worktree of a project.
2. Hold a write lock on the main checkout's `.codescout/usage.db` longer than the writer waits.
3. Make a tool call.

The line is expected beside the main checkout's database. By the code it lands in the worktree's `.codescout/`, and goes away with the worktree. A call pinned to another workspace differs the same way: its row goes to the pinned project's database, its line to the focused project.

## Root cause

`src/usage/mod.rs`: `write_content` picks the database as `worktree_main_root(root).unwrap_or(root)`, where `root` comes from `with_project_at(workspace_override)`. `note_dropped_row` writes under `self.agent.project_root()`, which is the focused project of the default workspace (`src/agent/mod.rs`, `project_root`), and applies neither step. Its doc comment says "home project", which is not what `project_root()` returns.

## Evidence

The door writer does it the other way: `note_dropped_door_row` (`src/usage/door.rs`) takes the database's root.

## Fix

Not done. Candidate: resolve the line's folder the way `write_content` resolves `db_root`, with the focused project as the fallback when the pinned one cannot be resolved.

## Tests added

None.

## Resume

Write a test that holds the lock on the main checkout's database with a worktree focused, and assert where the line is.

## Closed

Fixed on fix/dropped-usage-row-owner (18e27fa68; Opus r1 APPROVE; merged into experiments). Shared UsageRecorder::db_root_of(root) between write_content and note_dropped_row via WriteFailure { db_root, error }, so dropped tool_calls rows log into <db_root>/.codescout/usage-dropped-rows.log beside the database that lost the row (for linked worktrees, workspace pins, and pinned worktrees, falling back to focused db_root when pin resolution fails). Verified with 220 passing usage:: + 11 server:: tests and clean default + --no-default-features clippy.
