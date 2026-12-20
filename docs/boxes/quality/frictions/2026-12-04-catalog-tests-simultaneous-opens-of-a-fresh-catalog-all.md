---
kind: entry
status: wontfix
title: catalog::tests::simultaneous_opens_of_a_fresh_catalog_all_succeed fails once under parallel load with 'database is locked'
closed: 2026-12-20
created: 2026-12-04
entry_kind: friction
friction_kind: other
log:
- '2026-12-04 inbox created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-20 inbox -> wontfix codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 71d13fb6-69a1-4c81-a031-75bc3b531573
severity: low
status_since: 2026-12-20
tool: cargo-test
---

No detail given.

## Closed

Stale: `src/librarian/catalog` was deleted (e6b8d3df1, 2026-12-04, the day it was filed) and the test no longer exists; the successors are src/librarian/derived/schema.rs:645 and derived/vectors.rs:228, and the lock fix a4a37ffb5 landed 2026-11-28.
