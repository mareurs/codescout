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

## Resume

Capture the final scan's exit reason and elapsed time on recurrence before changing the fixture, scan budget, or removal behavior.
