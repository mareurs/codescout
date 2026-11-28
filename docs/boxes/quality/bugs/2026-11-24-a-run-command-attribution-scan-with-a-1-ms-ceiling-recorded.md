---
kind: entry
status: fixed
title: A run_command attribution scan with a 1 ms ceiling recorded 33083 ms under full-suite load
closed: 2026-11-28
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** `tools::run_command::attribution::tests::a_timed_out_scan_records_timed_out_and_still_says_nothing` failed once in a full `cargo test --lib` run. The scan it drives has a 1 ms ceiling (`AttributionEnv { timeout: 1 ms }`) yet recorded `elapsed_ms = 33083`, so the ceiling did not bound the time the scan took. If production behaves the same under load, a red build's attribution scan can hold a `run_command` response far past its ceiling. Not established: whether this is test-only load or a real unbounded wait.

**Symptom:**
```
thread 'tools::run_command::attribution::tests::a_timed_out_scan_records_timed_out_and_still_says_nothing' panicked at src/tools/run_command/attribution.rs:1731:9:
a 1 ms ceiling cannot record 33083 ms
test result: FAILED. 13048 passed; 1 failed; 25 ignored; 0 measured; 0 filtered out; finished in 510.72s
```

**Reproduction:** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib` on worktree `.worktrees/e6b-derived-writes-20261123` at merge commit `2690f9f95` (experiments `a70d03a22` merged into `feat/e6b-derived-writes-20261123`), 2026-11-24. Run alone (`cargo test --lib a_timed_out_scan_records_timed_out`) it passed: `1 passed; 0 failed ... finished in 0.11s`. One failure in one full run; not yet reproduced.

**Root cause:** not found. The assertion is `(1..30_000).contains(&recorded.elapsed_ms)` at `src/tools/run_command/attribution.rs:1731`. Where the 33 s went (spawn of python3, the kill, or the wait after the kill) was not measured.

**Evidence:** the output above, from the full-suite run's tail.

**Fix:** none yet.

**Tests added:** none.

**Resume:** read how `wip_author_diagnostic_with` applies `env.timeout` (where the clock starts, and whether the wait after a kill is bounded), then decide test flake versus an unbounded wait.

## Closed

Fixed in 5b528c83a (patch-id 65f9276e4cd5) on experiments: fix(run_command): bound the attribution stdin write by the scan ceiling and kill. Reviewed by an Opus reviewer by reading, and the commits passed the lean and default gate lanes and clippy.
