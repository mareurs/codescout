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
