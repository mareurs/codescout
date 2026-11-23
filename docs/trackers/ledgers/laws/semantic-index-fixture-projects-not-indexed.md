---
kind: entry
status: in-force
title: Semantic Index — Fixture Projects Not Indexed
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
revisit_by: 2027-02-21
status_since: 2026-11-23
---

The semantic index is populated for `codescout` only. The fixture projects (java-library, kotlin-library, python-library, rust-library, typescript-library, nav-eval-rust, edit-eval-rust) have no semantic index.
- In fixture projects skip `semantic_search`.
- Use `grep(pattern, path="tests/fixtures/<name>/src")` or `symbols(path="tests/fixtures/<name>/")`.
