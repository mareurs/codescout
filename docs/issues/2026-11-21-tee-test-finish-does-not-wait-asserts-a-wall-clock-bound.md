---
id: c909d1ba222da60f
kind: bug
status: open
title: the tee test finish_does_not_wait_for_a_stream_that_stays_open asserts a 5 s wall-clock bound and can fail on a machine that stalls the test
tags:
- cluster/unclassified
opened: 2026-11-21
owner: marius
severity: low
unverified: 'Not reproduced: no run under load was made. The risk is read from the test and from Tee::finish.'
---

# BUG: the tee test finish_does_not_wait_for_a_stream_that_stays_open asserts a 5 s wall-clock bound and can fail on a machine that stalls the test

## Summary
`finish_does_not_wait_for_a_stream_that_stays_open` (`src/cli/tee.rs`) keeps a stream open and asserts that `Tee::finish` returns in under 5 seconds. `finish` itself gives up only after the reader thread has been idle in `read` for two checks of 300 ms (about 0.6 to 0.9 s). The test passes with a margin of about 4 s on an idle machine. On a gate run under load the margin is a promise the machine does not make.

## Class fit
Classes checked: `cluster/assertion-satisfiable-by-accident` fails because the assertion cannot pass by accident, it can only fail by accident; `cluster/assertion-that-cannot-fail` fails because it can fail. Candidate class for a second instance: a new class, "a test asserts a wall-clock bound that the machine does not promise". No other member is filed yet.

## Symptom (Effect)
None observed. Plan B's gate ran this test green in every run (final gate: 12280 passed).

## Reproduction
Not yet reproducible — best lead: run `scripts/with-slot.sh cargo test --lib finish_does_not_wait` while the machine is loaded enough to stall a thread for several seconds (many concurrent test binaries), and see whether the assertion `finish waited for the open stream` fires.

## Environment
experiments at `ac236872e`, `src/cli/tee.rs`.

## Root cause
Read from `Tee::finish` (`src/cli/tee.rs:94-111`): the loop waits `GRACE` (300 ms) per round and breaks when `idle >= 2` (the thread idle in `read`) or when more than `OWED_MAX_BYTES` arrived. The test's bound is `Duration::from_secs(5)` and is the only wall-clock assumption. The second assertion, `tail == "partial"`, does not depend on the clock: while the reader thread has not yet entered `read`, `idle` stays 0 and `finish` keeps waiting.

## Evidence
The test body (`src/cli/tee.rs:331-344`) and `finish` above.

## Hypotheses tried
1. **Hypothesis:** the `tail == "partial"` assertion is also timing-dependent. **Test:** read `finish`: the `in_read` flag resets `idle` to 0, so a thread that has not started cannot yield an empty tail. **Verdict:** rejected.

## Fix
Not started. Option: widen the bound to 30 s (the bound proves "does not wait for ever", not "is fast"), or drive `finish` with a test-only `GRACE`.

## Tests added
N/A — not fixed.

## Workarounds
Re-run a red gate that names this test, and read its output before trusting a re-run.

## Resume
If this test ever goes red in a gate, record the load at that moment (`uptime`) in this file, then widen the bound.

## References
`src/cli/tee.rs`; plan `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md` (Task 2, final review).
