---
kind: entry
status: in-force
title: eval Fixture Workspace Isolation
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
revisit_by: 2027-02-21
status_since: 2026-11-23
---

- `edit-eval-rust` and `nav-eval-rust` declare their own `[workspace]` tables. Never add them as workspace members of codescout. Their `Cargo.lock` stays separate.
- `git restore tests/fixtures/edit-eval-rust/src` resets mutations. All `src/` files must be git-tracked, or the restore silently no-ops and mutations leak between eval cases.
