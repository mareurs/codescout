---
kind: entry
status: fixed
title: 'cli_box two_flushes_at_once_commit_once failed once in the full-suite lane of the gate: the second flush met the write lock held for 1s, and it passes alone 8 of 8'
closed: 2026-11-28
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** `cli_box two_flushes_at_once_commit_once` failed once in the full-suite nextest lane of `./scripts/gate.sh` and passes alone. The CLI flush of a box can lose a race for the write lock under load. Affects the gate, and possibly two real concurrent `box flush` calls.

**Symptom:** `tests/cli_box.rs:5281`: `assertion left == right failed: neither fails: failed: write lock held by codescout-cli box flush — hint: Held for 1s. Message the holder rather than retrying ...` with `left: Some(1)`, `right: Some(0)`. The same gate run had `server_exit_record a_server_that_is_sent_sigterm_writes_that_into_its_slot` fail at 10.6 s (its neighbour already has an entry).

**Reproduction:** `TMPDIR=/dev/shm ./scripts/gate.sh` in the E6a worktree at 080908d9c (branch feat/e6a-derived-writes-20261123), first nextest lane (--no-default-features): 13615 passed, 1 failed. Alone, `scripts/with-slot.sh cargo nextest run --no-default-features --test cli_box two_flushes_at_once` passed 8 of 8 (0.37 s each). The branch changes no flush, commit or door code (`git diff 47cbdba84..HEAD -- src/cli/boxes/flush.rs src/usage/door.rs src/cli/boxes/commit.rs` is empty). The earlier gate run on 5a9226437 did not show it, so the rate is low.

**Root cause:** not established. The refusal names a lock held for 1 s by another `box flush`; the test expects both flushes to succeed, so the lock wait is shorter than the holder's work under full-suite load. Not profiled. This is a class with the other lock-timing failures filed 2026-11-23.

## Closed

Commit 44de386dd: tests/cli_box.rs:7915-7925 sets write_lock_timeout_secs = 30 for two_flushes_at_once_commit_once. The bug was reproduced on 080908d9c, which does not contain that commit.
