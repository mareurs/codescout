---
kind: entry
status: inbox
title: The live overlay does not record files written with create_file or through run_command, so peer activity misses most of what a live session changes
created: 2026-12-27
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-12-27 inbox created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
session: 097928bc-cddd-4b86-94ea-4b1edcde9ae7
severity: med
status_since: 2026-12-27
tool: create_file
---

**Seen:** a session had 16 changed files in a shared checkout while `overlay_edit` held no row for it, so `peer_activity` could not warn another session.

**Cause (read in the code, 2026-12-27):** `record_observed_edit_for_abs_path` (`src/librarian/kg/overlay.rs`) is called only from `src/tools/edit_file/mod.rs`, `src/tools/markdown/edit_markdown.rs` and `src/tools/symbol/edit_code.rs`. `create_file` never calls it, and neither does a write made by a shell command.

**Size (one repository, the last 3 days of `usage.db`, successful calls):** `create_file` 237 calls in 81 sessions, `edit_file` 129 in 30, `edit_code` 53 in 4. So 237 of 419 calls to the edit tools (57%) leave no row. Shell writes come on top; their number is not known, because `effect_class` marks every command as a write unless the caller says otherwise. A part of the `create_file` calls writes scratch files outside a repository; that part was not split off.

**Reproduce:** in a session with an id, `create_file` a new file in a git checkout, then read `overlay_edit` in `<resident>/<repo>/overlay.db`: no row. Do the same with `edit_file`: one row.

**Wanted:** `create_file` records like the other edit tools. For the shell, a cheap way could be the changed paths of `git status` at the end of a command that the caller did not mark as a read.
