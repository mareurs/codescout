---
kind: entry
status: fixing
title: 'codescout writes a PANIC to .codescout/crash.log at process shutdown: ''A Tokio 1.x context was found, but it is being shutdown'' (tokio-1.50.0 runtime/time/entry.rs:602); 18 such lines in one repository''s crash.log, 2 more in a fresh linked worktree within a day'
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:1dc3d811-3b6f-4779-b62b-4ddec5f32030'
- '2026-12-20 inbox -> fixing codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
session: 1dc3d811-3b6f-4779-b62b-4ddec5f32030
severity: low
status_since: 2026-12-20
tool: codescout
---

## Evidence (auto)

- row 425373 · call:box overseer/design/list · - · 2026-12-20 06:10:51.847 · exit code 2: no collection "overseer/design" has a readme under docs/boxes/<box>/; pass the address or the name of an existing collection, as `codescout box` lists them

## Now

Fixed on `experiments` in commit `043bd240d`: isolated `current_thread` runtimes + `shutdown_background()` in `concept_search/attach.rs::run_with_timeout` and `server.rs::record_refusal_row` prevent outer runtime shutdown from waking timers at `tokio/runtime/time/entry.rs:602`. Regression test added. Verified on `3edcb9ad3`: `cargo test --lib` (782 passed, 0 failed), `cargo test --test cli_box -- core_promote` (4 passed, 0 failed), `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings). Release binary rebuilt at 2026-12-20 21:05; pending `scripts/friction-probe.py` re-measurement for `fixed-verified`.
