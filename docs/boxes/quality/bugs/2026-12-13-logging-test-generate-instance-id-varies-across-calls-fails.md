---
kind: entry
status: fixed
title: logging test generate_instance_id_varies_across_calls fails although its comment puts a collision at 1 in 65536
closed: 2026-12-17
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-15 open -> landed codescout:anonymous'
- '2026-12-17 landed -> fixed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-17
---

## Summary
`logging::tests::generate_instance_id_varies_across_calls` (`src/logging.rs`) failed once in 4 runs of `cargo test --lib -- tools::symbol lsp:: logging` on 2026-12-13, with no change to `generate_instance_id`. The test asserts that two calls give different 4-hex-char ids; its comment puts the chance of a collision at 1 in 65536.

## Symptom (Effect)
`thread 'logging::tests::generate_instance_id_varies_across_calls' panicked at src/logging.rs:505:9` (the `assert_ne!`). The other 3 runs passed.

## Root cause
Not established. `generate_instance_id` builds a new `RandomState` per call, hashes the process id and keeps 16 bits. Within one process `RandomState::new()` derives its keys from a per-thread seed, so the two hashes may be more correlated than the comment assumes; not checked.

## Next
Read how `RandomState::new()` derives keys in Rust 1.99, and measure the collision rate of two calls in one thread (for example 100 000 pairs). If the ids are meant to differ between processes only, the test asserts the wrong property.

## Now

On `c8c48fc69`, a standalone Rust 1.99.1 probe compiled the `generate_instance_id` function from the committed source and compared 1,000,000 consecutive pairs on one thread. 17 of those pairs were equal. This measures the test's comparison, with no estimate of collision rates across processes.

A collision also affects production startup. The diagnostic layer used the truncating opener at the selected filename. With a pre-existing `diagnostic-a123.log`, the regression initially read an empty file where it had written `previous diagnostics`.

The diagnostic writer now reserves its filename atomically and tries the next four-digit ID on a collision. The two deterministic regression tests check preservation of existing bytes and the retry with wraparound from `ffff` to `0000`. They replace the tests of random variation and standalone ID format. All 15 logging tests passed. Integration verification is pending.

## Fix provenance

- **SHA:** `f3644162c7ac548355e022f6fec3db280df53860` (`fix/diagnostic-log-collisions`)
- **patch-id:** `73ad9e1ef7936947b0bf9bc519acdb98e75f7c1a`

## Closed

Verified 2026-12-17 on HEAD 0fb7ddf6d: patch of f3644162c is in HEAD. The failing test generate_instance_id_varies_across_calls no longer exists in src; logging::tests::diagnostic_log_retries_an_occupied_id_and_keeps_the_file and diagnostic_log_open_preserves_an_existing_file pass in a full nextest --lib run (13210 passed).
