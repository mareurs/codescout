---
kind: entry
status: done
title: 'artifact-identity E8-4: renaming the field and compiling found the one live reader a grep could not'
closed: 2026-12-24
created: 2026-12-04
entry_kind: win
log:
- '2026-12-04 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The roadmap row for E8-4 said "542 fixture occurrences, 198 builder sites". A grep for `ctx.catalog` cannot tell live code from `#[cfg(test)]` modules. In a scratch worktree I renamed `ToolContext.catalog` and ran `cargo check --lib`: 4 errors, in 3 files. One is a real reader, `doctor fix=export_augmentations` (`doctor.rs:1188`). A second `cargo check --all-targets` gave 205 E0609 and 3 E0560 in the `lib test` target, about 30 files. `doctor.rs` has 70 and `old_row.rs` 18; the roadmap's builder-site count does not appear, because tests build contexts through helpers.

**Without it:** the plan would have dropped the field in one task and hit `export_augmentations` (R2) late, or treated 542 sites as live work.

**Worth keeping:** To size the removal of a field, rename it in a scratch worktree and read the compiler, once for the non-test build and once for all targets.

## Closed

A general habit that names nothing of this repository. Size a field removal by renaming it and reading the compiler.
