---
kind: entry
status: fixed
title: cutover export gives the project write lock a 250 ms budget, and a gate run under load 48 to 62 timed out on it once
closed: 2026-11-28
created: 2026-11-24
entry_kind: bug
last_observed: 2026-11-19
log:
- '2026-11-24 open created codescout:be5c3984-2bd4-45c8-897a-3b17ba6e951e'
- '2026-11-26 open -> zombie codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-26 edited:last_observed codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-28 zombie -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** `codescout cutover export` waits at most 250 ms for the project write lock. Under heavy machine load the in-process queue can use the whole budget, and the export refuses with "the project write lock is not free". One gate run failed on it. The cause is not isolated and the failure has not been reproduced.

**Symptom:** First gate run on a `call_graph` fix, 2026-11-19, load average 48 to 62: `cli::cutover::tests::build_from_a_project_below_the_git_root_builds_the_git_roots_catalog` failed after 0.511 s with `The cutover did not run: the project write lock is not free: timed out before checking cross-process write lock — hint: In-process queue exhausted the write-lock budget`. It passed alone (0.29 s) and in the second gate run (11784 passed).

**Reproduction:** Not reproduced. Measured 2026-11-20 with the test binary run directly and pinned to one CPU: 20 of 20 passed with no extra load (slowest 154 ms wall), and 20 of 20 passed with 60 busy loops on the same CPU (slowest 9979 ms wall, about 65 times slower). Memory pressure (swap, page faults) and a cgroup limit were not tried.

**Root cause:** Unverified. Code: `src/cli/cutover.rs:259` sets `LOCK_ATTEMPT` to 250 ms and `:328` calls `take_at(&lock_root, LOCK_ATTEMPT, "cutover export")`. `src/agent/write_guard.rs:254` refuses with "In-process queue exhausted the write-lock budget. Retry shortly." when its in-process queue used the whole budget. The test is `src/cli/cutover.rs:2263`. How long the queue took in the red run was not measured.

**Evidence:** [[bug-fix-session-log:F-250]] (part 1 only; the TMPDIR red in the same entry is fixed). One red in all recorded runs.

**Fix:** None chosen. Options: a larger budget for `cutover export`, or a retry. Not built.

**Tests added:** none.

**Resume:** Reproduce under memory pressure or a cgroup limit, and time the queue inside `write_guard::acquire` in the red case before choosing a budget.

## Closed

Fixed in 6159ca647 (patch-id 4b49bea506c2) on experiments, reviewed by an Opus reviewer and green in the gate: All three items fixed in one commit.  1. checkout.lock: IGNORED_AT_ACTIVATION is now [&str; 8] and adds .codescout/checkout.lock and .codescout/checkout.lock.holder. The three pinning tests in src/memory/mod.rs are updated, and the loop test is the proof (both names must appear exactly once). I did 
