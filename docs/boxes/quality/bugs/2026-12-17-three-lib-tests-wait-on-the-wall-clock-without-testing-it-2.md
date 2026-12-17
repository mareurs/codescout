---
kind: entry
status: taken
title: 'Three lib tests wait on the wall clock without testing it: 2 use the 1500 ms promote budget, 1 asserts 900 ms, and 6 of 6 loaded runs fail'
anchors:
- src/cli/boxes/scratch.rs sha256:afb9590a05ef1c88c73b5e98560a0146009024a7122f7260eec01330b1146166
- src/librarian/tools/artifact.rs sha256:7c650112b6cef1fc51380dcc126996a3c53296bb484b7e72fbd291e02c98623a
claimed_by: claude-session-2026-12-17-triage
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 open -> taken codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 edited:claimed_by codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-17
---

## Summary

Three lib tests depend on the wall clock without testing it, so they fail under load. Two of them use `SCRATCH_PROMOTE_BUDGET` (1500 ms) through the test helper `P::promote` in `src/cli/boxes/scratch.rs`, although neither tests the budget: the root-view step stops at the budget and answers `left open (time budget spent)`. The third asserts `started.elapsed() < 900 ms` in `a_doc_read_takes_no_checkout_lock` (`src/librarian/tools/artifact.rs`). Affected: every gate run on a loaded machine. It is a member of the class in [[2026-11-22-eight-lib-tests-fail-when-the-suite-runs-on-cores]], with other tests and a cause that is visible in the code.

## Symptom

```
assertion `left == right` failed
  left: ["scratch: gone-1: promoted 1, left open 1 (time budget spent)"]
 right: ["scratch: gone-1: promoted 2, left open 0"]      (scratch.rs:3836)
assertion failed: started.elapsed() < std::time::Duration::from_millis(900)   (artifact.rs:649)
```

## Reproduction

`git rev-parse HEAD` 0a9b06b10 (experiments).

1. Natural: `cargo nextest run --lib --no-default-features --stress-count 6` failed 1 of 6 iterations (the slow one, 144 s against 101 s): `the_root_view_promotes_the_friction_and_residual_of_a_dead_session` (6.4 s) and `a_doc_read_takes_no_checkout_lock` (4.4 s).
2. Under load: 32 `yes` loops on cores 60-63 and the test run pinned to the same cores, `--stress-count 6` of `test(promote_dead_tests::) | test(a_doc_read_takes_no_checkout_lock)`: 6 of 6 iterations failed. `the_root_view_promotes_the_friction_and_residual_of_a_dead_session` and `a_duplicate_title_without_this_entrys_provenance_leaves_the_source_open` failed 6 of 6 (`time budget spent`), `a_doc_read_takes_no_checkout_lock` 1 of 6.

The same 40 iterations of the usage.db row tests of [[2026-11-22-tests-that-read-a-usage-db-row-after-a-refused-call-fail]] without load, and the 6 full-suite iterations, passed: this entry does not touch that one.

## Root cause

`promote_dead_tests::P::promote` passes `SCRATCH_PROMOTE_BUDGET` to `promote_dead_in`, whose step checks `Instant::now()` against a deadline before each entry (`promote_one`). On a loaded machine the first entry's add takes longer than 1500 ms, and every later entry stays open. Only `a_spent_budget_leaves_the_entries_open` tests the budget, and it passes its own budget.

`a_doc_read_takes_no_checkout_lock` holds the checkout lock with `write_lock_timeout_secs = 1`. A read that took the lock would wait that second and refuse, so the `unwrap()` and the key check already prove it did not wait. The 900 ms assertion only measures the load.

## Fix

Give the tests that do not test the budget a budget no loaded machine spends (`TEST_BUDGET`, 120 s), and drop the elapsed assertion of the read test with a comment that says why the `unwrap()` is the proof.

## Tests added

The tests are the fix. Evidence is the loaded run: 6 of 6 red before, the same run after.

## Resume

Branch `fix/clock-free-tests`.
