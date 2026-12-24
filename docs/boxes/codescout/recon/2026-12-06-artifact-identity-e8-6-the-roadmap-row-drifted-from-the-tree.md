---
kind: entry
status: done
title: 'artifact-identity E8-6: the roadmap row drifted from the tree after E8-5'
closed: 2026-12-24
created: 2026-12-06
entry_kind: friction
log:
- '2026-12-06 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the E8 roadmap row E8-6 and its E8-0 notes said: move the tracker CLI's cutover imports into `tracker_migration/`; move `scope_of`/`Scope` out of `derived/old_catalog.rs` because `text/entry_section.rs` calls it; delete `DocSource::of_members` and `worktree_registration`. On `experiments` `a1949929e`: `text/entry_section.rs` no longer names `scope_of` (E8-5 T4 `e6b8d3df1` removed it); `worktree_registration` exists only in `tests/fixtures/old-catalog-schema.sql:141`; `DocSource::of_members` has a live caller (`tools/doctor/population.rs:740`); `cutover::code_refs::read_by_a_program` has a live non-migration caller (`tools/event_create.rs:323`), and `tracker_migration/` is temporary (claude-plugins `migrating-trackers/references/removal.md`), so `code_refs` cannot live there. `doctor fix=export_augmentations` (R2) still imports `cutover::old_rows`, `cutover::sidecars` and `derived::old_catalog` (`tools/doctor.rs:1100-1231`).

**What I did:** the E8-6 plan moves `code_refs.rs` to `src/librarian/code_refs.rs`, `declared_sidecar` to `augmentation_sidecar.rs`, `SIDE_FILE_SUFFIXES` to `derived/guard.rs`; keeps `of_members`; deletes the doctor fix with its schema fields and CLI flags; drops the `scope_of` move.

**Worth keeping:** a roadmap row written before four slices ran is a list of names to grep, not a list of facts; grep every name on the tree before planning the slice.

## Closed

The work it describes has ended. Roadmap row drift for one slice. (src/librarian/code_refs.rs (E8-6 moves landed))
