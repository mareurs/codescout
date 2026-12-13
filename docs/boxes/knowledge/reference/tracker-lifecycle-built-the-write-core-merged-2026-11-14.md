---
kind: entry
status: in-force
title: 'Tracker lifecycle: Built: the write core (merged 2026-11-14, fast-forward to 941a5ad19)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

Pure library functions in `src/librarian/lifecycle/write.rs` (tests in `write/tests.rs`): `entry_template`, `new_entry`, `change_status`, `change_fields`, `WriteProblem`; tools part 1 (next section) added `update_entry`. No I/O, no catalog. Plan `docs/superpowers/plans/2026-11-14-tracker-lifecycle-write-core.md`, spec `docs/superpowers/specs/2026-11-14-lifecycle-write-core-design.md`. Every `Ok` text is re-read through `frontmatter::parse`, `entry::parse_entry` and `entry::validate_entry`.

**Part of:** [[tracker-lifecycle-what-is-built-and-what-is-parked-updated]]
