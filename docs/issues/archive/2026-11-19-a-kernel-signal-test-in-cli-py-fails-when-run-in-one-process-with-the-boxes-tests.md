---
id: 5e06d45c6cdb1d8b
kind: bug
status: fixed
title: 'BUG: a signal test in cli::py fails when run in one cargo test process with the boxes:: tests'
tags:
- cluster/repro-env-diverges-from-gate-env
closed: 2026-11-19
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

A test-only process-wide lock. `Forwarding::install()` takes `SERIAL` (a `Mutex<()>` under `#[cfg(test)]`, `src/cli/py/signals.rs`) before it resets the statics, and the guard lives in the `Forwarding` until it drops, so tests that install signal forwarding run one at a time. Production code is unchanged. Reviewed by an Opus reviewer (Approved, no Critical or Important findings); gate green on the rebased tree; `cli::py::signals cli::py::env --test-threads=4` failed before and passed 10 of 10 after (implementer's run), and once in the reviewer's run.

## Fix provenance

- **SHA:** `d16fefa41` (`experiments`)
- **patch-id:** `4c7698cf5475`
- **SHA:** `eeae15076` (`experiments`)
- **patch-id:** `e92deed76e36`

## Tests added

None new: the existing test `cli::py::signals::unix::tests::a_kernel_signal_before_the_child_is_sent_on_and_one_after_is_not` is the regression test; it failed 10 of 10 with `cli::py::signals cli::py::env` at 4 threads before the fix.

## Workarounds
Run the test alone, or run the suite through `./scripts/gate.sh` (nextest).

## Resume

Closed. Residual, not filed: the lock serializes `Forwarding`s with each other, not with `tokio::signal` handlers in the `lsp` client tests, where a `Forwarding` drop can restore `SIG_DFL` over tokio's handler (matters only if a real signal arrives).

## References
- `src/cli/py/signals.rs:354-386`
- `docs/superpowers/plans/2026-11-18-box-minors-2.md` (the wave whose targeted run showed it)
