---
kind: entry
status: open
title: stock_observer_wire_records_pinned_effects_and_rootless_api_calls times out (Elapsed) under a wide cargo test --lib run and passes alone
created: 2026-12-14
entry_kind: bug
log:
- '2026-12-14 open created codescout:83f69e80-d732-4bda-b086-0ade997e270e'
severity: low
status_since: 2026-12-14
---

**Summary:** `server::guide_hint_tests::stock_observer_wire_records_pinned_effects_and_rootless_api_calls` failed once with `called Result::unwrap() on an Err value: Elapsed(())` at `src/server/native_context_tests.rs:95`, the 30 s `tokio::time::timeout` around a wire read. It passed alone right after (10 tests in 2.5 s).

**Symptom:** one failure out of 1506 in `scripts/with-slot.sh cargo test --lib -- prompts:: run_command output_buffer job_record path_security command_summary read_file_job_log server::guide_hint_tests` (264 s, other sessions building on the machine), on branch `fix/bg-pipe-stop-tee` forked from `experiments` at `8e53857d8`.

**Reproduction:** not reproduced; seen once under load.

**Root cause:** unknown. Probably the 30 s wire timeout against a loaded machine; not verified.

**Fix:** none yet.

**Tests added:** none yet.

**Resume:** if it recurs, record the load and which wire read waited.
