---
kind: entry
status: open
title: cli_box two_flushes_at_once_commit_once failed once in the full lean nextest lane, not reproduced alone or under stress
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:51c3a5ae-f1cb-41a5-b22b-5db9731117c1'
status_since: 2026-11-22
---

**Observed:** In the second gate of the batched-commits branch (rebased head a8a0d8c33), `cargo nextest run --workspace --no-default-features` ran 12,852 tests: 12,851 passed, `codescout::cli_box two_flushes_at_once_commit_once` failed after 1.676 s. The default-feature lane (12,950 tests) passed. The failure text was not kept (the gate prints no lane output; the rerun used a grep that dropped the assertion message).

**Not reproduced:** 8 solo runs, 10 runs of the whole `cli_box` file under nextest (131 tests), and 80 runs of this one test with 16 at a time: all green.

**Test:** tests/cli_box.rs, two `box flush` processes started together on 20 recorded entries; it asserts both exit 0, one new commit, and exactly one `committed 20 entries in bugs: ` plus one `nothing to commit` answer, and the record file gone.

**Suspects (unverified):** the second process answering something other than `nothing to commit\n` when it takes the lock after the first (for example a sweep line), or a lock wait on a loaded machine. A busy lock is exit 1 by design, but 1.676 s is far below the default 5 s timeout.

**To do:** rerun the lean lane in a loop with the assertion messages kept (`--no-capture` or the full failure block), then fix the test or the flush.
