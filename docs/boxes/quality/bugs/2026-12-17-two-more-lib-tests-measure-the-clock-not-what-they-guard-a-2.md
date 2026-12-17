---
kind: entry
status: fixed
title: 'Two more lib tests measure the clock, not what they guard: a 2 s bound on a linear function and an "and more" text that a 400 ms scan cut can not give'
anchors:
- src/concept_search/parse.rs sha256:d880f15336c46e9d4e50711e759f1e50cd09f2ac82df61cdea45fb0c69bdd544
- src/tools/native_provenance_fence/holders.rs sha256:8e32a851aed13c3c8d7ab6379bfa5218588def3a69ef7aa6b40d739e961af2e0
claimed_by: claude-session-2026-12-17-triage
closed: 2026-12-17
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 open -> taken codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 edited:claimed_by codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 taken -> landed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 landed -> fixed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-17
---

## Summary

Two more lib tests fail under load because they measure the wall clock instead of what they guard. `counting_a_large_output_is_not_quadratic_in_its_files` (`src/concept_search/parse.rs`) asserts `took < 2 s` for a linear function; `describe_says_and_more_when_more_processes_hold_the_file_than_it_lists` (`src/tools/native_provenance_fence/holders.rs`) asserts the text `and more` although the 400 ms `/proc` scan, which is meant to be cut by time, can be cut before it finds any holder. Found by one full-suite run under load. Same class as [[2026-12-17-three-lib-tests-wait-on-the-wall-clock-without-testing-it-2]] and [[2026-11-22-eight-lib-tests-fail-when-the-suite-runs-on-cores]]. Affected: gate runs on a loaded machine.

## Symptom

```
took 2.307433126s                                         (parse.rs:878)
the list was cut and the text must say so:  (the search for processes with the file open stopped early and found none; a process started inside a fenced call keeps the lock after the call ends)   (holders.rs:477)
```

## Reproduction

`git rev-parse HEAD` b40a287cf (experiments). 32 `yes` loops and the run pinned to cores 60-63, `cargo nextest run --lib --no-default-features --no-fail-fast` over the whole suite (13222 tests, 2255 s): exactly these two tests failed.

## Root cause

`hits_from_stdout` is linear (a `HashSet` of seen files), so the 2 s bound measures the load: a linear pass over 200k lines took 2.3 s on four loaded cores. `processes_with_open` stops after 400 ms and sets the cut flag; with no holder found, `render` writes `stopped early and found none` and not `and more`. The row `provenance_fence.holders_listed` in `src/tools/core/cap_probe.rs` already says the test "can pass through that bound"; it can only when the cut falls after the first holder.

## Fix

First test: compare with a linear reference measured in the same run (a quadratic scan is orders of magnitude slower, load scales both). Second test: accept either statement that the list is not the whole set (`and more` or `stopped early`); a missing cut flag still gives neither.

## Tests added

The tests are the fix (`5441a59ef`). Evidence, load = 128 `yes` loops on cores 62-63 with the run pinned to them, `--stress-count 6` of both tests: 0 of 6 iterations passed before (`took` 7 to 10 s against 2 s; `stopped early and found none`), 6 of 6 after, with the final code. A first load of 32 loops on four cores did not reproduce it (6 of 6 passed before the fix): the load needed is heavier than that. Ratio of the call to a linear pass, measured: 1.2 unloaded, 1.0 to 1.4 loaded, 111 for a quadratic dedupe in `hits_from_stdout` (12.9 s against 116 ms); the bound is 20. The other mutation, the cap branch of `processes_with_open` returning `false`, still fails the holders test with twelve holders listed and no marker.

## Resume

Branch `fix/clock-free-tests-2`.

## Fix provenance

- **SHA:** `5441a59effda8135484a16cfed4eaef9e436e95f` (`experiments`)
- **patch-id:** `0235e4e4889100c367a819379affe2e0a1b86809`

## Closed

Verified 2026-12-17: loaded run 0 of 6 before and 6 of 6 after on the final code, both mutations killed, gate green on 5441a59ef, merged in experiments. Not covered: any other test whose bound measures the load; one full-suite run under load (32 loops on cores 60-63) found only these two failures of 13222.
