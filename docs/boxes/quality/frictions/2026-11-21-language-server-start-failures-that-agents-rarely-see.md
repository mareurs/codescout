---
kind: entry
status: inbox
title: Language-server start failures that agents rarely see
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-11-21
tool: lsp_events
---

**Observed:** kotlin expired build 423, java disconnect 347, rust mux lock 107, kotlin mux lock 142

**Why it waits:** Known bugs (see [[quality-frictions:FR-3]]); no agent-side friction measured because `lsp_events` has no `session_id`.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.
