---
kind: entry
status: fixed
title: A signal test of cli::py fails when the test run starts with SIGINT ignored
closed: 2026-12-27
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:dccb64c1-06b5-49a7-8584-974c28ba712f'
- '2026-12-27 open -> landed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-27 landed -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-27
---

**Summary:** `cli::py::signals::...the_handler_stays_after_a_run_that_a_signal_reached...` fails when the process that starts the tests ignores SIGINT (a script started in the background by a non-interactive shell does), and passes with the default disposition.

**Measured:** 2026-12-26, whole lib suite in the worktree of `feat/promote-ruling`: red with SIGINT ignored, green with the default. That branch does not touch the file; not run on `experiments` alone.

**Impact:** a background gate or test run is red for a reason that is not in the change.

**Fix (proposal):** the test sets the SIGINT disposition that it needs before it starts, or skips with a named cause.

## Now

Fixed in `c8647f4af` (merged into `experiments` at `0f2238a90`).

- Production `Forwarding::install` intentionally leaves `SIG_IGN` untouched; fixed the test-side assumption in `src/cli/py/signals.rs` by adding a panic-safe RAII `SignalScope` (backed by a re-entrant `#[cfg(test)]` `SerialGuard`) that snapshots and restores `SIGINT`/`SIGTERM`/`SIGHUP` dispositions and sets `SIG_DFL` explicitly for the retention test, resetting child dispositions to `SIG_DFL` in `pre_exec` for test child helpers, and adding `an_ignored_signal_stays_ignored_across_install_and_drop`.
- Verified: `cargo test --lib -- cli::py::signals` passed `6/6` under `SIG_DFL`, `SIGINT = SIG_IGN`, and `SIGINT = SIGTERM = SIGHUP = SIG_IGN`, plus `tests/safety_comments.rs` (`3/3`), `cargo clippy --lib --tests` and `--no-default-features --lib` (0 warnings), and `rustfmt --check`.

## Fix provenance

- **SHA:** `c8647f4af814da91e9ca421ad4d2cbd7889b4c93` (`experiments`)
- **patch-id:** `7f8cf458e3d7119db8c1bd7d2643ecac6e563619`
