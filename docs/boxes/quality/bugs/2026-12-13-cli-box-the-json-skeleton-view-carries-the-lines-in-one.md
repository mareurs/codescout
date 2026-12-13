---
kind: entry
status: fixed
title: 'cli_box the_json_skeleton_view_carries_the_lines_in_one_object failed once: stderr held the derived-index build-lock wait line'
anchors:
- tests/cli_box.rs#the_json_skeleton_view_carries_the_lines_in_one_object sha256:d6de150828d9e73132568d4751314f7ceb1a412d950ac20ee82a1ad07341c54b
closed: 2026-12-13
created: 2026-12-13
entry_kind: bug
last_observed: 2026-12-13
log:
- '2026-12-13 open created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-13 open -> fixed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
related:
- '2026-11-26-cli-box-two-skeleton-calls-at-once-leave-one-valid-skeleton'
severity: low
status_since: 2026-12-13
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
No second builder is needed, and the line itself shows it: `acquire_at` slept one poll (25 ms) after every refused try, so a real wait logs `waited_ms` of 25 or more. The failed run logged `waited_ms=1`: the first try took the lock, and the clock read 1 ms between that try and its result on a loaded machine. The old code logged any `waited_ms > 0`.

## Evidence
The log of the failed gate run, lines 27447-27470. The test `two_skeleton_calls_at_once_leave_one_valid_skeleton` (bug `2026-11-26-cli-box-two-skeleton-calls-at-once-leave-one-valid-skeleton`) is a sibling in the same file with the same kind of symptom, a failure under full-suite load that did not repeat; its entry asks for the failure text of the next occurrence, and this is a different test with a text in hand.

## Fix
Commit `e6f51007b`: `lock_at` reports a wait only when a try met a holder, and `acquire_at` logs from that report. The assertion stays strict.

## Tests added
`a_free_lock_reports_no_wait_however_long_the_clock_says_it_took` and `a_lock_taken_after_a_holder_let_go_reports_the_wait` in `src/librarian/derived/build_lock.rs`. The first test cannot slow the clock, so it pins the report, not the old timing: the old `waited_ms > 0` version passes it on an idle machine, and a version that reports a wait for a free lock fails it (checked by mutation). Gate green in a clean worktree: 14088 lean, 14201 default, 3168 Python.

## Resume
Decide the fix by finding the second builder: run the test with `RUST_LOG` at info under load and log the process of each build.

## Closed

Fixed by `e6f51007b`. The log line "waited for another build" was false for a free lock: a real wait sleeps 25 ms first, and the failed run logged `waited_ms=1`. The lock now reports a wait only when a try met a holder. Not reproduced before the fix (the timing needs a loaded clock); the cause is shown by the code and by the logged value, and the tests pin the report. Gate green in a clean worktree.
