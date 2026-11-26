---
kind: entry
status: in-force
title: eval Fixture Workspace Isolation
anchors:
- tests/fixtures/edit-eval-rust/Cargo.toml sha256:523a6325ac30f94d91b9f4804d8bfac069974066608b904a974bf097a19b9ec0
- tests/fixtures/nav-eval-rust/Cargo.toml sha256:889d4d7efc9817aae81d96c0023866f40f4f1fc54531c5b6e8edc6286e661244
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 in-force confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
revisit_by: 2027-02-21
status_since: 2026-11-26
---

- `edit-eval-rust` and `nav-eval-rust` declare their own `[workspace]` tables. Never add them as workspace members of codescout. Their `Cargo.lock` stays separate.
- `git restore tests/fixtures/edit-eval-rust/src` resets mutations. All `src/` files must be git-tracked, or the restore silently no-ops and mutations leak between eval cases.
