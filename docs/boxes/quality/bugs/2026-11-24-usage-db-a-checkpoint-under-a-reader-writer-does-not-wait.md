---
kind: entry
status: fixed
title: 'usage db a_checkpoint_under_a_reader/writer_does_not_wait failed once each under full-suite load: the checkpoint took about 107 ms against a 100 ms bound'
closed: 2026-11-28
created: 2026-11-24
entry_kind: bug
last_observed: 2026-11-24
log:
- '2026-11-24 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-26 open -> zombie codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-26 edited:last_observed codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-28 zombie -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** Two timing tests of the usage log, `usage::db::tests::a_checkpoint_under_a_reader_does_not_wait` (`src/usage/db.rs:3376`) and `a_checkpoint_under_a_writer_does_not_wait` (`src/usage/db.rs:3417`), each failed once in a full `cargo test --lib` run. Each passes alone. They assert that `door_checkpoint_if_wal_large` gives up in under 100 ms (`src/usage/db.rs:3397`, `:3427`). Affected: anyone who reads a full lib run as a gate.

**Symptom:** `the checkpoint waited 106.956752ms for the reader` (one full run); the writer variant failed the same way in an earlier full run (about 107 ms).

**Reproduction:** Seen on `feat/e6b-derived-writes-20261123` at `d9af35efa`, E6b Task 11 implementer, `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib`. Not reproduced on demand. `cargo test --lib usage::db::tests` alone: 83 passed.

**Root cause:** Not measured. Likely a wall-clock bound under CPU contention: the 100 ms limit covers scheduling delay of a loaded machine, not only the busy wait the test means to exclude. Same class as [[2026-11-23-usage-door-a-held-write-lock-drops-the-row-within-the]].

**Evidence:** The Task 11 report, `.superpowers/sdd/2026-11-23-artifact-identity-plan-e6-derived-writes/task-11-report.md` in that worktree (git-ignored), section "Tests and results".

**Fix:** None yet. A candidate: assert that the checkpoint does not wait for the lock holder (for example, compare against the configured busy timeout, or measure that it returns before the holder releases) instead of a fixed 100 ms wall-clock bound.

**Tests added:** None.

**Resume:** Run `cargo test --lib usage::db::tests` under synthetic CPU load (for example `stress -c $(nproc)`) to reproduce, then change the bound.

## Closed

Fixed in b1fafe8ed (patch-id c7a72dc1e85c) on experiments, reviewed by an Opus reviewer and green in the gate: All three items are fixed in one commit. (1) and (2): the three timing tests no longer use fixed wall-clock bounds. The two checkpoint tests set the door's busy timeout to 5 s and assert under 2 s. The door test asserts under 4 s. (3): normalize_err_family returns None for tool box and py, so a scri
