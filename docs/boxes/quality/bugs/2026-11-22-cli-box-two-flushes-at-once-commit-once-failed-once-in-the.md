---
kind: entry
status: mitigated
title: cli_box two_flushes_at_once_commit_once failed once in the full lean nextest lane, not reproduced alone or under stress
closed: 2026-11-23
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:51c3a5ae-f1cb-41a5-b22b-5db9731117c1'
- '2026-11-23 open -> mitigated codescout:51c3a5ae-f1cb-41a5-b22b-5db9731117c1'
status_since: 2026-11-23
---

**Observed:** In the second gate of the batched-commits branch (rebased head a8a0d8c33), `cargo nextest run --workspace --no-default-features` ran 12,852 tests: 12,851 passed, `codescout::cli_box two_flushes_at_once_commit_once` failed after 1.676 s. The default-feature lane (12,950 tests) passed. The failure text was not kept (the gate prints no lane output; the rerun used a grep that dropped the assertion message).

**Not reproduced:** 8 solo runs, 10 runs of the whole `cli_box` file under nextest (131 tests), and 80 runs of this one test with 16 at a time: all green.

**Test:** tests/cli_box.rs, two `box flush` processes started together on 20 recorded entries; it asserts both exit 0, one new commit, and exactly one `committed 20 entries in bugs: ` plus one `nothing to commit` answer, and the record file gone.

**Suspects (unverified):** the second process answering something other than `nothing to commit\n` when it takes the lock after the first (for example a sweep line), or a lock wait on a loaded machine. A busy lock is exit 1 by design, but 1.676 s is far below the default 5 s timeout.

**Second occurrence (2026-11-22, branch fix/box-batched-supersede-20261122, head 543a7c3bf, which does not touch flush or the flush test):** `./scripts/gate.sh` failed this test in BOTH Rust lanes of one run (lean 1.974 s, default 3.789 s). The lanes ran at the same time, so the machine was loaded. The first gate run of the same head had passed it (12,932 of 12,932). Nine solo runs passed (0.36 s each). The failure block nextest printed holds `test two_flushes_at_once_commit_once ... FAILED` and an EMPTY stderr: no assertion text and no panic line. So the test ends without the message of any of its three assertions, or the process is killed.

**Cause (read from a kept failure block, third occurrence, 2026-11-22, branch fix/box-batched-supersede-20261122 rebased on experiments b2d4f4a0d, lean lane 2.677 s):** the assertion `neither fails` fails with `left: Some(1) right: Some(0)` and the text `write lock held by codescout-cli box flush — hint: Held for 1s.` The shared test fixture writes `write_lock_timeout_secs = 1` into the project file (tests/cli_box.rs:29), and `flush` waits that long (`flush_with` calls `write_lock::take_at(root, timeout, "box flush")`). The second flush gives up after 1 s when the first one still holds the lock while it commits 20 files. On a loaded machine that takes longer than 1 s. The earlier note in this entry that the wait is the 5 s default was wrong for this fixture. The failure rate on this machine: lean lane 2 of 3 gate runs, default lane 1 of 2 runs that finished (the first default run ended on a full RAM tier), the lanes running together each time. The test is not wrong about the design (a busy lock is exit 1 on purpose); it needs a wait that is longer than the commit can take, or the commit must be small.

**Seen on 2026-11-22 in three more Rust lanes (branch rebased on 4a8bf6ab8, 3 commits, none touching flush or the lock):** gate 2 failed in both lanes, gate 3 in the default lane only; the lean lane of gate 1 and gate 3 passed. The failure block was kept: `assertion left == right failed: neither fails: failed: write lock held by codescout-cli box flush — hint: Held for 1s. Message the holder rather than retrying`, left Some(1), right Some(0), at tests/cli_box.rs:5268. The test ran 2.1 s to 3.7 s in the gate, against 0.37 s alone. It passed 5 of 5 alone and 3 of 3 inside the whole `cli_box` binary. So the second flush process meets a lock held by the first and exits 1 under machine load, which fits the lock-wait suspect and not the sweep-line suspect.\n\n**To do:** rerun the lean lane in a loop with the assertion messages kept (`--no-capture` or the full failure block), then fix the test or the flush.

## Closed

Fixed in the test only: tests/cli_box.rs rewrites project.toml with write_lock_timeout_secs = 30 for this test (44de386dd on the batched-commits branch, in experiments since 7d5bcc6e2). The product behaviour stays: a busy write lock is exit 1 and keeps every record. Mitigated, not fixed-verified: two full gate runs (lean and default lanes) passed it under load after the change; before it, the lean lane failed it in 2 of 3 gate runs.
