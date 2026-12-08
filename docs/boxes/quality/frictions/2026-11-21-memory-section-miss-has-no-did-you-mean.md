---
kind: entry
status: not-a-friction
title: '`memory` section miss has no did-you-mean'
closed: 2026-12-08
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
- '2026-12-08 inbox -> not-a-friction codescout:f1253ca4-b7e4-4b78-b7ce-04f6573549b6'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-12-08
tool: memory
---

**Observed:** 50 rows, 30 sessions; 44 recovered on the next call

**Why it waits:** Recovers in one call.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Closed

Not a friction, 2026-12-08. A `memory` section miss already names the fix: since 2026-11-09 (before this entry) every `no sections matched` reply in usage.db carries `hint: available sections: <the full list>`, or says the memory has no sections (checked on 20 rows from 2026-11-09 to 2026-12-08, and by 3 live calls on `architecture`). A did-you-mean would not save a call: the agent needs one more call either way, and the list gives the exact heading. Limit: a near miss such as `Key Abstraction` gets the list, not a single guess.
