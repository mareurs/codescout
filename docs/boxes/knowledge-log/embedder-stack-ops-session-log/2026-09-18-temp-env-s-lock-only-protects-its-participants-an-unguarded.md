---
kind: entry
status: done
title: temp_env's lock only protects its participants — an unguarded ambient-env reader raced two new tests and red the real gate
closed: 2026-09-18
created: 2026-09-18
entry_kind: friction
status_since: 2026-09-18
archived: 2026-11-30
---

## F-11 — temp_env's lock only protects its participants — an unguarded ambient-env reader raced two new tests and red the real gate

**Valid:** dated 2026-09-18

**Observed:** The first gate run for Task 8 (`workspace(status)` reporting the
resolved embedding settings) red on `status_reports_the_live_backend_and_what_is_compiled_in`
— a test I hadn't touched's logic, only its ground-truth derivation (fixed a
separate staleness earlier in the same edit). `left: "remote-http" right:
"local-onnx"`: its own real response said remote-http; its own independently-
computed ground truth said local-onnx.

**Cause:** two NEW tests I added (`project_status_embeddings_model_reflects_an_
env_override_not_project_toml`, using `temp_env::async_with_vars` to set
`CODESCOUT_EMBEDDING_MODEL`) ran CONCURRENTLY with the pre-existing test, which
reads the SAME ambient env directly (`embedding_env::read`) with NO
serialization at all. `temp_env`'s mutex only protects its own participants —
an untagged reader in the SAME test binary sees the transient value mid-flight.
This is the EXACT hazard `tests/retrieval_unit.rs`'s own header comment already
names for `set_var` vs `temp_env`, generalized one level: it also applies to
`temp_env` (a participant) vs a plain `std::env::var`/`embedding_env::read`
call (a non-participant) — the lock only ever protects who takes it.

**Fix:** `#[serial_test::serial]` (bare, this crate's existing default group —
no new group name introduced) on the two new tests AND the three pre-existing
tests in `src/tools/config/tests.rs` that read this same ambient env as ground
truth. Verified by running the affected module 5× consecutively post-fix
(all green) and then the real full gate (green).

**Why this counts as a WIN too, not purely friction:** the race was caught by
the ACTUAL GATE, not merely inferred — "run the reproduction" applied to my own
new code, not just to a bug report. And fixing it surfaced a second, unrelated
staleness in the same test (`status_reports_the_live_backend_...`'s own
ground-truth derivation only checked the two PRE-Task-5b deprecated env names,
missing the canonical `CODESCOUT_EMBEDDING_*` family entirely) — fixed
alongside, using the shared `embedding_env::read` utility rather than
re-hardcoding the (now three-name) list a second time.

**Rests on:** `src/tools/config/tests.rs`; `tests/retrieval_unit.rs`'s own
`set_var`-vs-`temp_env` comment, generalized.

**Index row:** | F-11 | 2026-09-18 | med | test-isolation | fixed-verified | `temp_env`'s lock protects only its participants — a plain ambient-env reader in the same test binary raced two new env-mutating tests and reproduced in the real gate |
