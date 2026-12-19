---
kind: entry
status: open
title: onboarding test the_creates_record_their_phases_and_do_not_change_the_calls_outcome fails under a full cargo test --lib run and passes alone
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:0ce94214-127a-4c6c-942a-cb8e0be46caf'
severity: low
status_since: 2026-12-18
---

## Symptom

`tools::onboarding::no_clobber_create_tests::the_creates_record_their_phases_and_do_not_change_the_calls_outcome` failed once in a full `scripts/with-slot.sh cargo test --lib` run on branch feat/box-entries-across-branches (2026-12-18, Task 1 of the box-entries-across-branches plan). Run alone, it passes. The change under test there did not touch src/tools/onboarding.

## Not yet known

The failure output was not kept, so the cause (shared state, timing, temp dir, env) is not known. Reproduce with repeated full `--lib` runs and keep the panic text.

## Update 2026-12-19 (HEAD 7ad7148e4): not reproduced under load

Ran the nine `no_clobber_create_tests` plus `stock_observer_wire_records_pinned_effects_and_rootless_api_calls` alone, 40 stress iterations, with 64 `yes` loops pinned to the 4 cores of the run (400 test runs, 3641 s): 40/40 iterations passed, 0 failures. Nextest printed SLOW lines (over 60 s; over 120 s at iterations 4, 16 and 35) for this test in 35 of the 40 iterations, yet its PASS times in iterations 39 and 40 were 5.9 s; I did not explain that gap. No test failed, and this test has no timeout of its own that it crosses. The failure of 2026-12-18 was a full `--lib` run, so shared state with other tests (not load on this test alone) is still possible. Next step if it recurs: keep the run's panic text (`--no-fail-fast` output) and file it here.
