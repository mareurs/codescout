---
id: a08b8d70c5867f5d
kind: bug
status: open
title: provenance_fence_context native_formatter_sanitizes_the_actual_shell_environment failed once in a full default lane and passed alone and on rerun
tags:
- cluster/unclassified
opened: 2026-11-17
---

# BUG: provenance_fence_context native_formatter_sanitizes_the_actual_shell_environment failed once in a full default lane and passed alone and on rerun

## Summary

During the E3 landing gate on merge commit `f4ff6d7c0`, the default lane failed one test: `tools::provenance_fence_context::tests::native_formatter_sanitizes_the_actual_shell_environment`. The same test passed alone 3 of 3 times. A rerun of the full gate on the same commit was green (default lane 11194 of 11194). The cause is NOT established.

## Class fit

No reserved cluster class fits an intermittent single-test failure with an unknown cause, so this bug takes the sanctioned escape hatch `cluster/unclassified` instead of a forced fit that would corrupt the counts promotion reads.

## Symptom (Effect)

One default-lane test red in one gate run; green in the next run on identical code. E3 did not touch `provenance_fence_context`.

## Reproduction

Not reproduced. Alone: 3 of 3 passes. Full-lane rerun on the same commit: green.

## Environment

Gate: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh`, run in worktree `.worktrees/e3-key-addressing-20261117`. At the time `/tmp` held 56,841 stale `codescout-native-provenance-test-*` directories. The test's coordination root in test builds is `/tmp/codescout-native-provenance-test-<pid>-<threadid>`.

## Root cause

Unknown. Do not attribute it to the stale directories: that is a co-occurring fact, not a tested cause. A with-and-without run (clean `/tmp` prefix versus the current state) would settle it.

## Evidence

- Red gate run on `f4ff6d7c0`: one default-lane failure, the test named above.
- Alone: 3 of 3 passed.
- Rerun of the full gate on `f4ff6d7c0`: all lanes exit 0.
- Count of stale dirs in `/tmp` matching `codescout-native-provenance-test-*`: 56,841.

## Hypotheses tried

None tested. Candidate to test first: the test's coordination root lives in the shared `/tmp`, outside the gate's `/dev/shm` temp base, so it can see state from other processes.

## Fix

N/A — under investigation.

## Tests added

N/A — nothing fixed yet.

## Workarounds

Rerun the lane.

## Resume

Run the test in a loop under a gate-like parallel load, with and without the stale `/tmp` directories, and read its failure message.

## References

- `src/tools/provenance_fence_context.rs` (test module)
- Related environmental bug `3c5fa35d9d2754a7` (stray `.git` dirs under `/tmp`), a different failure.
