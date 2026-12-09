---
kind: entry
status: fixed
title: '"The compiler found every call site" is only true for what you compiled'
closed: 2026-08-11
created: 2026-08-11
entry_kind: finding
status_since: 2026-08-11
archived: 2026-11-28
---

## F-5 — "The compiler found every call site" is only true for what you compiled

**Observed:** Task 6 review.

**Got:** the deliberate signature break was supposed to make the compiler enumerate every `RetrievalClient::from_env` caller. It enumerated 14. `tests/retrieval_e2e.rs` is `#![cfg(feature = "retrieval-e2e")]`, which none of the gate runs enabled, so four more sites went unseen and the branch did not compile under that feature. Real count: 18.

**Probable cause:** a green gate is evidence about the configurations it ran, and feature-gated code is invisible to configurations that exclude it.

**Fix:** the four sites, plus `cargo check --features retrieval-e2e --all-targets` in CI's feature-check job. Archived bug `0863519e142b71bc` is the same failure for `server-stack`.

**Severity:** high — this is the fifth instance of the class on this branch alone.

**Status:** fixed-verified.

**Index row:** | F-5 | 2026-08-11 | high | verification | fixed-verified | "The compiler found every call site" is only true for the feature sets you compiled |
