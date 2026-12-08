---
kind: entry
status: wontfix
title: provenance_fence_context native_formatter_sanitizes_the_actual_shell_environment failed once in a full default lane and passed alone and on rerun
closed: 2026-12-08
created: 2026-11-22
entry_kind: bug
last_observed: 2026-11-22
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-26 open -> zombie codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-26 edited:last_observed codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-12-08 zombie -> wontfix codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
status_since: 2026-12-08
---

## Summary

During the E3 landing gate on merge commit `f4ff6d7c0`, the default lane failed one test: `tools::provenance_fence_context::tests::native_formatter_sanitizes_the_actual_shell_environment`. The same test passed alone 3 of 3 times. A rerun of the full gate on the same commit was green (default lane 11194 of 11194). The cause is NOT established.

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

## Closed

2026-12-08: not reproduced. 30 runs of the named test in a loop on the main checkout: 30 passed, 0 failed. The one earlier failure has no cause on record. Reopen with the failing output if it returns.
