---
kind: entry
status: open
title: 'cli_box the_json_skeleton_view_carries_the_lines_in_one_object failed once: stderr held the derived-index build-lock wait line'
created: 2026-12-13
entry_kind: bug
last_observed: 2026-12-13
log:
- '2026-12-13 open created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
related:
- '2026-11-26-cli-box-two-skeleton-calls-at-once-leave-one-valid-skeleton'
severity: low
status_since: 2026-12-13
anchors:
- tests/cli_box.rs#the_json_skeleton_view_carries_the_lines_in_one_object sha256:d6de150828d9e73132568d4751314f7ceb1a412d950ac20ee82a1ad07341c54b
---

## Summary
The test `the_json_skeleton_view_carries_the_lines_in_one_object` in `tests/cli_box.rs` failed once in a full `./scripts/gate.sh` run (lane `default`, 14198 of 14199 passed, 2026-12-13). It then passed alone, in three more runs of the whole `cli_box` binary (364 of 364 each time) and in one more full `cargo nextest run --workspace` (14199 of 14199). Not reproduced.

## Symptom
The panic is at `tests/cli_box.rs:12757`, the assertion that stderr holds only lines with `derived index refreshed`. The stderr of the failed run held three INFO lines:
- `codescout::librarian::derived::build_lock: waited for another build of this derived index waited_ms=1`
- two `derived index refreshed` lines (`history: Walked, work: Full(NoCheckout)`, then `history: Reused, work: Incremental { reread: 1 }`).
The first line does not contain `derived index refreshed`, so the assertion fails.

## Reproduction
Not reproduced. It showed in one full-gate run, on a machine that had other sessions running builds and tests beside it.

## Root cause
Proven: the assertion is stricter than the code. A call that finds the build lock of the derived index taken logs a `waited for another build` INFO line before its own `refreshed` line, so stderr has a second legitimate line and the test rejects it.
Unknown: which process held the build lock, in a fixture repository that this one test owns. The test makes two `boxed` calls one after the other; a background build from the first call is the first suspect, and nothing measured it.

## Evidence
The log of the failed gate run, lines 27447-27470. The test `two_skeleton_calls_at_once_leave_one_valid_skeleton` (bug `2026-11-26-cli-box-two-skeleton-calls-at-once-leave-one-valid-skeleton`) is a sibling in the same file with the same kind of symptom, a failure under full-suite load that did not repeat; its entry asks for the failure text of the next occurrence, and this is a different test with a text in hand.

## Fix
None. Two candidates: the assertion accepts the `waited for another build` line as well, or the call that builds the index does not log a wait of a few milliseconds at INFO.

## Tests added
None.

## Resume
Decide the fix by finding the second builder: run the test with `RUST_LOG` at info under load and log the process of each build.
