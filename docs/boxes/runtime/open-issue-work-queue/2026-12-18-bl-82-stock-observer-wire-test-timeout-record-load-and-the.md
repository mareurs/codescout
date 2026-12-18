---
kind: entry
status: open
title: 'BL-82: stock_observer wire test timeout: record load and the waiting read on recurrence'
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 2. **Bug:** [[2026-12-14-stock-observer-wire-records-pinned-effects-and-rootless-api]]

**Next:** Keep open; on recurrence record the load and which wire read waited. Do not raise the 30 s guard.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: Flaky, one sighting, not reproduced at 4x load; the 30 s wire guard is at src/server/native_context_tests.rs:~95. 712dede8f is not a fix: it changes the run_command background tee (command_summary.rs, inner.rs).
