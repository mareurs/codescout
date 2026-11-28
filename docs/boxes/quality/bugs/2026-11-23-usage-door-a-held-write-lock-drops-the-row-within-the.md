---
kind: entry
status: fixed
title: 'usage door a_held_write_lock_drops_the_row_within_the_timeout failed once under full-suite load: the door waited 2.19s against a 1500 ms bound, and it passes alone'
closed: 2026-11-28
created: 2026-11-23
entry_kind: bug
last_observed: 2026-11-23
log:
- '2026-11-23 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-26 open -> zombie codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-26 edited:last_observed codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-28 zombie -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** The test `usage::door::tests::a_held_write_lock_drops_the_row_within_the_timeout` (`src/usage/door.rs:973`) failed once in a full `cargo test --lib` run and passed in the next full run of the same tree. It reds a full lib run for the session that meets it.

**Symptom:** Reported by the E6b Task 8 implementer, 2026-11-23, in a full `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib` run in the worktree `.worktrees/e6b-derived-writes-20261123`: the assertion `elapsed < 1500 ms` failed with `the door waited 2.19s`. The verbatim panic line was not kept; the report file quotes `"waited 2.19s"`.

**Reproduction:** Not reproduced. The next full run of the same tree, `5655233a7` (branch `feat/e6b-derived-writes-20261123`), passed: `test result: ok. 12904 passed; 0 failed; 25 ignored; ... finished in 520.09s`. The implementer reports the test passes alone.

**Root cause:** Probable, not measured. The test holds `BEGIN IMMEDIATE` on `usage.db` and asserts that `record_call` returns within a wall-clock bound of 1500 ms (`src/usage/door.rs:1000-1003`), while the door's busy timeout is 250 ms (doc comment at `:970-971`). Under full-suite load the call plus its error path took 2.19 s. The branch changed nothing under `src/usage/` (`git diff --stat 8fa5cc932..5655233a7 -- src/usage/` is empty), and the test takes no `write_guard` file lock, so the E6b checkout lock is not involved. Not examined: which part of `record_call` used the time (the busy wait, the dropped-row log line, or scheduling).

**Evidence:** The two full runs above. The worktree's `cargo test --lib` ran beside other sessions' builds on one machine.

**Fix:** None yet. Candidates: measure the time inside the door rather than around the call, or widen the bound with a comment that names the load it allows.

**Tests added:** None.

**Resume:** Count further full lib or gate runs that fail on it. If it fails again, time the parts of `record_call` in the failing run before choosing a fix.

## Closed

Fixed in b1fafe8ed (patch-id c7a72dc1e85c) on experiments, reviewed by an Opus reviewer and green in the gate: All three items are fixed in one commit. (1) and (2): the three timing tests no longer use fixed wall-clock bounds. The two checkpoint tests set the door's busy timeout to 5 s and assert under 2 s. The door test asserts under 4 s. (3): normalize_err_family returns None for tool box and py, so a scri
