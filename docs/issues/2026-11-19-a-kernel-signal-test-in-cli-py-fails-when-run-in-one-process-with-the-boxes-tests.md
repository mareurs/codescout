---
id: '05989cf41a693a4e'
kind: bug
status: open
title: 'BUG: a signal test in cli::py fails when run in one cargo test process with the boxes:: tests'
tags:
- cluster/repro-env-diverges-from-gate-env
opened: 2026-11-19
owner: marius
severity: low
---

# BUG: a signal test in cli::py fails when run in one cargo test process with the boxes:: tests

## Summary
`cli::py::signals::unix::tests::a_kernel_signal_before_the_child_is_sent_on_and_one_after_is_not` fails at `src/cli/py/signals.rs:385` when `cargo test -p codescout --lib -- boxes:: cli::py` runs it. It passes alone and with the filter `cli::py` alone. It fails on `experiments` without the box minors wave, so that wave does not cause it. The full gate runs tests through `cargo nextest`, which starts one process per test; the gate was green on the same tree.

## Class fit
The test fails in one test environment (one shared `cargo test` process with a combined filter) and passes in the gate environment (one nextest process per test). The reproduction environment differs from the gate environment, which is the trait of this class. It differs from the class's other members because the failing environment is a developer's targeted run, not a CI lane.

## Symptom (Effect)
`assertion failed: received.contains(libc::SIGTERM)` at `src/cli/py/signals.rs:385:13`. The earlier assertions of the test pass, including the child exit code 0 at line 380.

## Reproduction
1. From a checkout of `experiments` (commit `fd5ed737e`, no box minors wave): `scripts/with-slot.sh cargo test -p codescout --lib -- boxes:: cli::py`.
2. Result: 158 passed, 1 failed (the test above). On the branch with the wave: 171 passed, 1 failed, twice in a row.
3. `scripts/with-slot.sh cargo test -p codescout --lib -- a_kernel_signal_before_the_child_is_sent_on` passes. `-- cli::py` alone passes (82 passed, 1 ignored).

## Environment
Linux, Rust test profile, slot-leased `CARGO_TARGET_DIR`, 2026-11-19.

## Root cause

Mechanism read from the code; the interleaving itself was not observed. Narrowed on 2026-11-19 in `experiments`:

- The ambient `TMPDIR` is not the cause: the failure also occurs with an empty `TMPDIR=/dev/shm/...`.
- Concurrency is the trigger: `--test-threads=1` passes all 172 tests of `boxes:: cli::py`; `--test-threads=2`, `4` and `8` each fail this test (2 threads: 171 passed, 1 failed; 8 threads also failed `cli::py::env::tests::two_syncs_at_once_leave_one_good_env`).
- The other tests that matter are in `cli::py::env`: 10 runs of 10 with `-- cli::py::signals cli::py::env --test-threads=4` failed this test every time; 10 runs of `cli::py::signals boxes::run_verb` and 10 of `cli::py::signals cli::py::run` all passed.
- Shared state: `MASK`, `LAST`, `CHILD`, `PENDING` and `LEADER` are process-wide statics (`src/cli/py/signals.rs:146-159`). `Forwarding::install()` resets all of them to zero, and it runs in every `Watch::start()`. `Watch::start()` is called by `run_script` (`src/cli/py/run.rs:205`) and by `run` in `src/cli/py/env.rs:1386`, which every installer step of `sync` goes through.
- Probable sequence: this test calls `forward(SIGTERM)` (sets `MASK`), spawns `sleep`, then reads `MASK` in `wait()`. A concurrent `env` test that reaches `Watch::start()` in that window zeroes `MASK`, so `received.contains(SIGTERM)` is false. The earlier assertions pass because they read the child's exit status, not `MASK`.
- Not explained: `cli::py` alone (82 tests) passed on 2026-11-19 earlier, while `cli::py::signals` + `cli::py::env` fails every time; the window depends on scheduling.

## Evidence
- Runs on 2026-11-19: three runs with the combined filter failed in the same way; the single-test run and the `cli::py` run passed.
- The test body is `src/cli/py/signals.rs:354-386`.

## Hypotheses tried
None.

## Fix
None yet.

## Tests added
N/A: not fixed.

## Workarounds
Run the test alone, or run the suite through `./scripts/gate.sh` (nextest).

## Resume

Prove the sequence before fixing: print `MASK` after `install()` in a scratch copy, or run the signal test with exactly one `env` test that calls `run` (for example `every_installer_step_runs_in_the_container`) 10 times. Then choose the fix with the operator: (a) a process-wide test lock held by every test that calls `Watch::start()` (or `Forwarding::install()`), or (b) read `MASK` per `Forwarding` instance and not from statics. Option (b) changes production code; option (a) is test-only. Workaround for now: run the test alone, or run the suite through `./scripts/gate.sh` (nextest, one process per test).

## References
- `src/cli/py/signals.rs:354-386`
- `docs/superpowers/plans/2026-11-18-box-minors-2.md` (the wave whose targeted run showed it)
