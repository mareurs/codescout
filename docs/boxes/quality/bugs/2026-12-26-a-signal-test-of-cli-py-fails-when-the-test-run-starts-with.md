---
kind: entry
status: open
title: A signal test of cli::py fails when the test run starts with SIGINT ignored
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:dccb64c1-06b5-49a7-8584-974c28ba712f'
severity: low
status_since: 2026-12-26
---

**Summary:** `cli::py::signals::...the_handler_stays_after_a_run_that_a_signal_reached...` fails when the process that starts the tests ignores SIGINT (a script started in the background by a non-interactive shell does), and passes with the default disposition.

**Measured:** 2026-12-26, whole lib suite in the worktree of `feat/promote-ruling`: red with SIGINT ignored, green with the default. That branch does not touch the file; not run on `experiments` alone.

**Impact:** a background gate or test run is red for a reason that is not in the change.

**Fix (proposal):** the test sets the SIGINT disposition that it needs before it starts, or skips with a named cause.
