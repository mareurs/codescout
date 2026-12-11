---
kind: entry
status: open
title: The worktree removal gate can fail on its final process scan
anchors:
- scripts/worktree-remove.sh sha256:6a8b5d4c1ab72ffbbe3f351e8ed7621cfa33c0b02b2c35229dd94c9605d88136
created: 2026-11-27
entry_kind: bug
last_observed: 2026-11-27
log:
- '2026-11-27 open created codescout:anonymous'
severity: low
status_since: 2026-11-27
---

## Summary

The default Rust lane failed in the worktree-remove integration suite when the process scan after signaling two test holders did not return a trusted result. The same test passed in isolation immediately afterward.

## Symptom

In `stop_signals_the_mux_before_the_other_holders`, the script signaled the test mux and test cargo holders in the expected order and both exited. The command then returned 5 instead of 0, printed `the holders could not be established: a process scan timed out or failed (limit 10s)`, and left the fixture directory present.

## Reproduction and evidence

The 2026-11-27 `./scripts/gate.sh --check` run recorded the failure in `codescout::worktree_remove_script the_worktree_remove_suite_passes` in the default lane. The lean lane passed. A targeted retry of `scripts/with-slot.sh --slot 0 cargo test --test worktree_remove_script the_worktree_remove_suite_passes -- --exact` passed.

## Root cause

The final scan did not return a usable result. The failure message combines timeout and other scan failures, so this run does not distinguish them. Keep the removal refusal when the real holder scan cannot be trusted. This is a different observed exit and phase from [[2026-11-22-worktree-remove-suite-failed-once-in-the-gate-with-exit-2]].

## Second occurrence

2026-11-30, `./scripts/gate.sh` on the tip `b7f5a9111` of `feat/e8-0-live-code-leaves-catalog-20261130` (a linked worktree): the lean lane failed `codescout::worktree_remove_script the_worktree_remove_suite_passes`; the default lane passed. The failure text was not captured (the gate output was cut to its last 60 lines), so the phase is not known. A targeted run of the test alone passed (22.9 s), and a rerun of the whole lean lane (`cargo nextest run --workspace --no-default-features`) passed 14676 of 14676, with this test at 23.4 s. This time it was the lean lane, last time the default lane.

## Resume

Capture the final scan's exit reason and elapsed time on recurrence before changing the fixture, scan budget, or removal behavior.

## Now

On 2026-12-11, controlled tests made the third scan return 124 or 42. The command returned 5 and kept the worktree registered in both cases. The previous diagnostic gave the same message for both and omitted the exit status and elapsed time.

The diagnostic now names the scan phase, the timeout wrapper's exit status, the elapsed milliseconds and the scan limit. The regression test distinguishes timeout (124), a killed scan (137) and another error (42) at the final scan. All three cases keep the directory and registration intact. The blocked FIFO fixture checks the initial timeout.

`bash tests/worktree-remove.sh` passed all 288 checks. `./scripts/gate.sh --check` passed, including the worktree removal suite in both Rust configurations. The intermittent failure did not recur during verification. On recurrence, use the phase, exit status and elapsed time to investigate it.

- **SHA:** `88a14b73bcd9d896a6a627666487b52e77f05d07` (`experiments`)
- **patch-id:** `1af7192afcdc56d4895752c7ad4fbf35c1401c06`
