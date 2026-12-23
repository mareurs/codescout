---
kind: entry
status: fixed-verified
title: 'codescout writes a PANIC to .codescout/crash.log at process shutdown: ''A Tokio 1.x context was found, but it is being shutdown'' (tokio-1.50.0 runtime/time/entry.rs:602); 18 such lines in one repository''s crash.log, 2 more in a fresh linked worktree within a day'
closed: 2026-12-23
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:1dc3d811-3b6f-4779-b62b-4ddec5f32030'
- '2026-12-20 inbox -> fixing codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
- '2026-12-23 fixing -> fixed-verified codescout:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
session: 1dc3d811-3b6f-4779-b62b-4ddec5f32030
severity: low
status_since: 2026-12-23
tool: codescout
---

## Evidence (auto)

- row 425373 · call:box <collection>/list · - · 2026-12-20 06:10:51.847 · exit code 2: no collection "<collection>" has a readme under docs/boxes/<box>/; pass the address or the name of an existing collection, as `codescout box` lists them

## Now

Fixed on `experiments` in commit `043bd240d`: isolated `current_thread` runtimes + `shutdown_background()` in `concept_search/attach.rs::run_with_timeout` and `server.rs::record_refusal_row` prevent outer runtime shutdown from waking timers at `tokio/runtime/time/entry.rs:602`. Regression test added. Verified on `3edcb9ad3`: `cargo test --lib` (782 passed, 0 failed), `cargo test --test cli_box -- core_promote` (4 passed, 0 failed), `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings). Release binary rebuilt at 2026-12-20 21:05; pending `scripts/friction-probe.py` re-measurement for `fixed-verified`.

Probe window 2026-12-21 10:58 on the 10:27 build (contains 043bd240d and 6b8e6ecce): 81 stdio `codescout start` processes in a throwaway repo, each sent a refused call (`read_file` with a `workspace=` pin that does not exist, so `record_refusal_row` runs) and stdin closed at once (40) or after the answer (40, plus 1 trial). All 81 exited 0, all 81 wrote their refusal row to usage.db, no `.codescout/crash.log` was created. Limit: no build from before 043bd240d exists on this machine, so the probe has not been shown to reproduce the panic on the old code; 0 panics here is consistent with the fix but does not prove it. The concept-search path (`attach.rs` `run_with_timeout`) was not probed: it needs a timed-out search in flight at shutdown. Left open for the field window: a Tokio-context panic in a real `.codescout/crash.log` after 2026-12-21 10:27 means not fixed; a long window without one is the evidence to close.

Baseline run 2026-12-22 03:50: a binary built from 374a0923f with 043bd240d reverted ran the same 81 stops (read_file refused by a missing workspace pin, stdin closed at once or after the answer): 81 exit 0, 81 usage rows, no crash.log, the same result as the release binary that holds the fix. The probe does not discriminate, so it is not evidence about the fix. A probe that can needs a recorder or search job still in flight when the runtime shuts down. Only the field window is left.

## Closed

Fixed by `043bd240d` and `6b8e6ecce`. Verified over a >26h clean field window (`2026-12-22 08:38 EET` -> `2026-12-23 10:52 EET`, `43,160` tool calls across `42,425` sessions): `.codescout/crash.log` remained untouched since `Dec 21 01:51` (`0` `tokio/runtime/time/entry.rs:602` panics) and `coredumpctl list --since "2026-12-22 08:38:00" codescout` returned `No coredumps found.`.
