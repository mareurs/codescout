---
kind: entry
status: inbox
title: '`write_scope_denied` on `edit_code` while `edit_file` on the same path succeeded'
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-11-21
tool: edit_code
---

**Observed:** 13 rows, 9 sessions; row 296252 against row 296251, 0.5 s apart

**Why it waits:** No scope-guard difference found in the call sites; whether row 296251 wrote the file is unverified (see [[quality-frictions:FR-6]]).

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.
