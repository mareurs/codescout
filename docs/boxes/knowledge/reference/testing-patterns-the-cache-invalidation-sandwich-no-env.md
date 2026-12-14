---
kind: entry
status: new
title: 'Testing patterns: the cache-invalidation sandwich, no env-mutating tests, fallback fixtures (checked 2026-12-14)'
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 new created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
anchors:
- src/lsp/client.rs sha256:50d34c196bac0e0266c3dc88355933b9d605aabbf4cc26395707b71ed705b2cf
- docs/conventions/test-env-isolation.md sha256:5891367f5d8c1866cc9b9690da68363f6f9f72f95944f03783730b66416ae316
---

**Moved from the topic `conventions` on 2026-12-14.** Every test, path and symbol below was checked against the tree that day.

- Cache-invalidation tests use a **three-query sandwich** (baseline → assert-stale → invalidate → assert-fresh), not two. The step-3 stale assertion is what makes it a *regression* test — it fails if the system ever changes to eager-reread. The former canonical example in `src/lsp/client.rs`, `did_change_refreshes_stale_symbol_positions`, no longer exists: it was replaced by `document_symbols_reflects_a_write_made_outside_codescout`, because its stale-assertion step pinned a defect (`symbols()` serving pre-checkout content after an external write) as if it were the contract. The replacement asserts the drift is repaired with no explicit flush, then that an explicit `did_change` is a no-op. Use the sandwich only when the stale reading is the intended behaviour.
- **Never write env-mutating tests.** `EnvGuard` + `#[serial_test::serial]` is option B in `docs/conventions/test-env-isolation.md` and is marked **NOT VIABLE** there: `#[serial]` locks only among *annotated* tests, so any untagged test elsewhere reading the same var still races, and `std::env::set_var` is process-global with no way to scope it. The guard restores faithfully and the race happens anyway. The class was removed project-wide (default-build UB warnings 119 → 0), which also deleted the two exemplars this text used to point at; the ruling itself lives in `docs/conventions/test-env-isolation.md`. Only `src/agent/mod.rs` still uses one — server-stack gated, explicitly exempt. Do option A instead: resolve env once at the edge into a struct and pass it inward (`LibrarianEnv::from_env`, `ServerEnv::from_env`, and `EmbedEnv::from_real_env` in `src/retrieval/config.rs` are the shape), then unit-test the decision as a pure function taking its inputs as arguments — no guard, no `#[serial]`, no cleanup, and they run in parallel. *Corrected 2026-08-11: this entry previously mandated the banned pattern, and a plan written from it propagated the instruction into three task briefs before an implementer read the convention doc and refused. See entry F-3 of the stream `local-onnx-embedding-session-log`: `docs/boxes/knowledge-log/local-onnx-embedding-session-log/2026-08-11-the-plan-mandated-a-test-pattern-the-crate-bans.md`.*
- Fallback-path tests gated on an exact-match miss must avoid substring overlap in fixtures (else the exact path fires first → false green). Assert on a path-specific marker so a mis-route fails loudly. See `docs/trackers/reconnaissance-patterns.md` R-16.
