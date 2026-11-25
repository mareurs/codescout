---
kind: entry
status: inbox
title: '`doc(create)` in a temp-rooted workspace'
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-11-21
tool: doc
---

**Observed:** 18 rows, 6 sessions; 5 refusals in 3 s in one session (rows 226850 to 226856); the hint names `CODESCOUT_ALLOW_TEMP_WORKSPACE=1`, which an agent cannot set mid-session

**Why it waits:** Inputs are empty, so the intent is unknown. The gate protects the shared catalog.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.
