---
kind: entry
status: fixed-verified
title: '`doc` unknown id returns `outcome=error` with no hint'
closed: 2026-11-28
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-11-28
tool: doc
---

**Observed:** 7 rows (row 229158)

**Why it waits:** Small; placeholder ids.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Closed

The `doc` unknown-id refusal now carries a hint: src/librarian/tools/get.rs:293 (unknown_id_refusal) and the derived-path text name `doc(find)` and `librarian(reindex)`, and the door row is a recoverable_error.
