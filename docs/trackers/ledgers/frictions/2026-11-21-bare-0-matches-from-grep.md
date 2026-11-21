---
kind: entry
status: inbox
title: Bare `0 matches` from `grep`
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-11-21
tool: grep
---

**Observed:** 443 rows with no scope named; next call the same `grep` 196, `run_command` 140

**Why it waits:** ADR 2026-08-27 clause 2: a trustworthy negative must stay quiet. The data cannot tell a true zero from a false one. Admit only with a proven false zero.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.
