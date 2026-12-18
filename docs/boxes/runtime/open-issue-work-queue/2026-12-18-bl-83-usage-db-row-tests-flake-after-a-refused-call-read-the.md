---
kind: entry
status: open
title: 'BL-83: usage.db row tests flake after a refused call: read the captured line on the next failure'
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 2. **Bug:** [[2026-11-22-tests-that-read-a-usage-db-row-after-a-refused-call-fail]]

**Next:** On the next failure read the captured `rows_for ... no row after` line first; no edit site yet. Do not call it fixed or ready.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: 2 failures in 35 stress iterations, cause unknown; diagnostics 01a93680a: `rows_for` src/server/exit_rows_tests.rs:31, `native_recorded_session` src/server/native_context_tests.rs:406.
