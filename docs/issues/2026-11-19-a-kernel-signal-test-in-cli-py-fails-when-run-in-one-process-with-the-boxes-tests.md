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
Unknown. Narrowed on 2026-11-19, in `experiments` at `1affb263d`:
- The ambient `TMPDIR` is not the cause: the failure also occurs with an empty `TMPDIR=/dev/shm/...` (the same bug family as `171ecb0b8c6ffdf8` does not explain this test).
- Not a logic error in the test alone: with `--test-threads=1` all 172 tests of `boxes:: cli::py` pass, including this one.
- Not one `boxes::` group alone: this test run together with `boxes::commit`, `boxes::run_verb`, `boxes::open`, `boxes::names`, `boxes::check` or `boxes::mod` passes (one run each, default threads).
- It fails only in the full combination `boxes:: cli::py` with default threads (4 runs of 4), and passes with `cli::py` alone (82 tests). The test uses process-wide state (`PENDING`, `Forwarding::install`) and a 1 s `sleep` child, so timing or load under parallel tests is a candidate; this is not tested.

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
Test the timing candidate: run `-- boxes:: cli::py` with `--test-threads=2`, `4` and `8`, and the signal test in a loop under artificial CPU load. State the mechanism (which other test and which shared state) before changing the test. Workaround for now: run the test alone, or run the suite through `./scripts/gate.sh` (nextest, one process per test).

## References
- `src/cli/py/signals.rs:354-386`
- `docs/superpowers/plans/2026-11-18-box-minors-2.md` (the wave whose targeted run showed it)
