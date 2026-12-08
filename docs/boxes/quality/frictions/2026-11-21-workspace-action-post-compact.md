---
kind: entry
status: fixed-verified
title: '`workspace(action="post_compact")`'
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
tool: workspace
---

**Observed:** 3 rows; the guide documents `post_compact=true`, the agent passed it as the action

**Why it waits:** Small.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Closed

Verified 2026-12-08 by running the call: workspace(action="post_compact") ran and returned flushed: true with a correction note ("read action='post_compact' as post_compact=true"). The fixing commit was not identified. Reopen with the failing output if it returns.
