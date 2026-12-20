---
kind: entry
status: not-a-friction
title: '`cwd_escapes_root` against `cd` inside the command'
closed: 2026-12-20
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
- '2026-12-20 inbox -> not-a-friction codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-12-20
tool: run_command
---

**Observed:** 20 rows; row 290879 moved the path into `cd` and ran

**Why it waits:** Sampled only.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Closed

A gate obeyed on the next call is healthy teaching (readme, 'What counts as a friction'). The cwd refusal is src/tools/run_command/inner.rs:114. usage.db holds 15 `cwd_escapes_root` rows (9 in December, the last 2026-12-18); in 14 of 15 the next `run_command` of the session succeeded, 5 of them with `cd`; the other was a recoverable error and the call after it succeeded. The entry states no ask. Residual: the gate is advisory, because `cd` inside the command bypasses it, and the hint does not name `workspace=`.
