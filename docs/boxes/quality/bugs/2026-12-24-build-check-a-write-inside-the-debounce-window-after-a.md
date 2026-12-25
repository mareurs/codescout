---
kind: entry
status: open
title: 'build check: a write inside the debounce window after a finished check is deferred and never replayed'
created: 2026-12-24
entry_kind: bug
log:
- '2026-12-24 open created codescout:f89fb351-d513-4860-a36f-08913d1233cd'
severity: low
status_since: 2026-12-24
---

**Summary:** in a shared checkout, a source write that lands after a check has ended but less than `debounce` after that check started gets no check. The build verdict then describes the tree before that write, until the next write.

**Root cause (read, not reproduced):** `may_start` (`src/agent/build_check.rs:218`) refuses for two reasons: a check runs, or the debounce window is open. `decide_start` calls `defer()` for both. Only the task of a running check calls `drain_pending`; when no check runs, nobody replays the deferred write. A check that ends fast (a held cargo lock, a skip) leaves the largest gap.

**Found by:** [[2026-12-01-auto-reindex-build-check-is-the-precedent-for-a-debounced]]

**Resume:** write a test for `decide_start` with a finished state and `now` inside the window, then drain after the rest of the window. The auto-reindex task has the trailing shape.

## Now

Read again 2026-12-25 at 74c0b89f8, still there: `decide_start` calls `defer()` both when a check runs and when the debounce window is open, and `drain_pending` has one caller, the loop of a running check in `on_source_write`. With no check running, nothing takes the deferred write. Not reproduced by a test yet.
