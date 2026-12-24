---
kind: entry
status: done
title: 'e8-1a: the writer guard cuts each file at its first #[cfg(test)], which is a test seam above live code in two writers'
closed: 2026-12-24
created: 2026-11-30
entry_kind: friction
log:
- '2026-11-30 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the E8-1a plan (Task 1) specifies the guard `the_live_writers_touch_no_old_catalog` as "drop everything from the first `#[cfg(test)]` line". In `src/librarian/tools/append_entry_derived.rs` the first one is a `thread_local!` test seam at line 333 with live code below it (`ctx.catalog.lock()` at 371); in `src/librarian/tools/event_create.rs` it is a seam inside a function at 488 with live `observe` (catalog observations insert, 540-555) below it. Both files are still EXEMPT, so nothing is green by mistake yet; Tasks 3 and 7 would get a guard blind to those lines.

**What I did:** reported it in the Task 1 review (worktree e8-1a-writers-drop-old-row-20261130, commit d5eafbb08) with the fix: cut at the test module declaration, or drop only the item each `#[cfg(test)]` attribute marks.

**Worth keeping:** a text guard that truncates at a marker needs the marker's every position checked in every file it will scan, not only the first file it is turned on for.

## Closed

The work it describes has ended. Writer guard of the E8-1a plan; the writers are gone. (src/librarian/catalog/ no longer exists (e6b8d3df1))
