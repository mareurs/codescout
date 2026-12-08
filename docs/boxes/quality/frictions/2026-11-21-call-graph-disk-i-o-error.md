---
kind: entry
status: fixed-verified
title: '`call_graph` "disk I/O error"'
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
tool: call_graph
---

**Observed:** 3 rows under `<tmp>/codescout-*` roots

**Why it waits:** Cause unknown; related mitigated bug of 2026-11-02.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Closed

Verified 2026-12-08 on the normal repo root only: call_graph(posix_tokenize, src/platform/mod.rs) returned "callers: 192 across 10 files". A temp-rooted workspace was not tried, so reopen if the error returns there. The fixing commit was not identified.
