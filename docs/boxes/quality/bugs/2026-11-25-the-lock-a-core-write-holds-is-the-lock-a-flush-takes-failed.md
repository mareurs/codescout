---
kind: entry
status: wontfix
title: the_lock_a_core_write_holds_is_the_lock_a_flush_takes failed once in a Task 8 run of the box-collections branch
anchors:
- src/cli/boxes/write.rs sha256:5fa8bbc9068b006ea000a370118fc3f6571241e5688d029fd6340f283fa7331e
closed: 2026-12-08
created: 2026-11-25
entry_kind: bug
last_observed: 2026-11-25
log:
- '2026-11-25 open created codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-11-26 open -> zombie codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-26 edited:last_observed codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-12-08 zombie -> wontfix codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
status_since: 2026-12-08
---

**Summary:** the async test `the_lock_a_core_write_holds_is_the_lock_a_flush_takes` (`src/cli/boxes/write.rs:4600`) failed once during the review of Task 8 of the box-collections branch. It was not filed then. Nothing about the failure was kept.

**Symptom:** not recorded. The ledger of the branch says only that the test flaked, with two siblings: `a_root_verb_runs_through_py_with_the_project_and_no_box_variables` (filed as `2026-11-22-a-cli-boxes-run-verb-test-failed-twice-in-about-30-runs`) and `usage::door::tests::a_held_write_lock_drops_the_row_within_the_timeout` (filed as `2026-11-23-usage-door-a-held-write-lock-drops-the-row-within-the`).

**Reproduction:** none. Not reproduced for this entry.

**Root cause:** not established. All three tests wait on a lock under a wall-clock timeout, so the same cause as `2026-11-22-eight-lib-tests-fail-when-the-suite-runs-on-cores` (oversubscribed cores) is a candidate, and nothing here shows it.

**Evidence:** the ledger line of Task 8, review 1. No output, no lane, no commit was recorded.

**Fix:** none.

**Tests added:** none.

**Resume:** run the test alone about 30 times, then in the full lane, and record the failing output. If it never fails, close this entry `zombie` with `last_observed` set.

## Closed

2026-12-08: not reproduced. 30 runs of the named test in a loop on the main checkout: 30 passed, 0 failed. The one earlier failure has no cause on record. Reopen with the failing output if it returns.
