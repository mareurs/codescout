---
kind: entry
status: not-a-friction
title: Bare `0 matches` from `grep`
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
tool: grep
---

**Observed:** 443 rows with no scope named; next call the same `grep` 196, `run_command` 140

**Why it waits:** ADR 2026-08-27 clause 2: a trustworthy negative must stay quiet. The data cannot tell a true zero from a false one. Admit only with a proven false zero.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Closed

Not a friction by decision, 2026-12-08. ADR `2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays` clause 2 keeps the plain zero of `grep` after a clean walk over a populated tree bare, and this entry says it waits for a proven false zero. None is recorded: the 443 rows cannot tell a true zero from a false one. Live check this session: `grep` for a token that exists nowhere in `src/cli` answers `0 matches`, and a glob that admits no file answers with the scope it examined (seen earlier in this session). Reopen with a row where a bare zero was wrong; the ADR names that case as its revisit condition.
