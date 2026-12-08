---
kind: entry
status: fixed-verified
title: Language-server start failures that agents rarely see
closed: 2026-12-08
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
- '2026-12-08 inbox -> fixed-verified codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-12-08
tool: lsp_events
---

**Observed:** kotlin expired build 423, java disconnect 347, rust mux lock 107, kotlin mux lock 142

**Why it waits:** Known bugs (see [[quality-frictions:FR-3]]); no agent-side friction measured because `lsp_events` has no `session_id`.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Closed

Verified 2026-12-08: symbols on a Kotlin directory now prints a warning: "the language server gave no symbols ... This build of kotlin-server has expired ... so this 0 is not evidence". The fixing commit was not identified. Reopen with the failing output if it returns.
