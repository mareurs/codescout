---
kind: entry
status: open
title: logging test generate_instance_id_varies_across_calls fails although its comment puts a collision at 1 in 65536
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
severity: low
status_since: 2026-12-13
---

## Summary
`logging::tests::generate_instance_id_varies_across_calls` (`src/logging.rs`) failed once in 4 runs of `cargo test --lib -- tools::symbol lsp:: logging` on 2026-12-13, with no change to `generate_instance_id`. The test asserts that two calls give different 4-hex-char ids; its comment puts the chance of a collision at 1 in 65536.

## Symptom (Effect)
`thread 'logging::tests::generate_instance_id_varies_across_calls' panicked at src/logging.rs:505:9` (the `assert_ne!`). The other 3 runs passed.

## Root cause
Not established. `generate_instance_id` builds a new `RandomState` per call, hashes the process id and keeps 16 bits. Within one process `RandomState::new()` derives its keys from a per-thread seed, so the two hashes may be more correlated than the comment assumes; not checked.

## Next
Read how `RandomState::new()` derives keys in Rust 1.99, and measure the collision rate of two calls in one thread (for example 100 000 pairs). If the ids are meant to differ between processes only, the test asserts the wrong property.
