---
kind: entry
status: open
title: open_ctx sets LIBRARIAN_CWD on the process, so two in-process callers of the doc door race and one writes into the other's checkout
anchors:
- src/cli/mod.rs#open_ctx sha256:25c45aa1c45b4affc7a67e13f8d98c4ae5c82004a6e487671c56b55d5466c378
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:b6c335ee-fe22-46c4-988b-3d13ea5b4cdd'
status_since: 2026-11-29
---

**Summary:** `crate::cli::open_ctx` (`src/cli/mod.rs:79`) passes `--project` on by `std::env::set_var("LIBRARIAN_CWD", p)`, then reads it back through `LibrarianEnv::from_env()`. In one process, two concurrent callers of `write::context_of` (every core write: `add`, `promote`, `end`, `supersede`, `reaffirm`, the rewrite verbs, `find --meaning`) race on that one variable. The loser's door resolves the winner's checkout. The CLI runs one command per process, so production is not affected. The lib test suite runs such tests in parallel.

**Symptom:** `cli::boxes::scratch::tests::promote_writes_the_full_entry_and_marks_the_source_promoted` failed once in four full `cargo test --lib cli::boxes` runs (branch `feat/scratch-box-20261129`, before its tests were serialized). The output was `NOT DONE — the entry cannot be created: entry_kind "ruling" is not declared in the collection readme ...; fix each problem named (box `k` declares entry_kinds: finding)`. Its own checkout's `k` declares `ruling, note`. `finding` is the readme of the concurrent test `a_refused_promote_leaves_the_source_byte_identical`, in another temp checkout.

**Reproduction:** run two tokio tests at once, each calling `write::add` on a different temp checkout that holds a box of the same key with different `entry_kinds`. About 1 in 4 full runs of `cli::boxes` failed.

**Root cause:** the process environment is shared state. `set_var` in one task and `from_env` in another interleave. Rule A of `docs/conventions/test-env-isolation.md` applies to production code here too: pass `cwd` as a value (`LibrarianEnv { cwd: Some(p), ..LibrarianEnv::from_env() }` into `open_ctx_with`) instead of through the environment. First check `src/cli/doc.rs:154` (`run_find` calls `LibrarianEnv::from_env()` itself, and may rely on the variable being set).

**Evidence:** the failing output above. The text of `open_ctx` at `src/cli/mod.rs:79-84`.

**Fix:** none yet. The scratch tests that reach the real door take one module-level lock (a mitigation inside that module only). `write.rs`'s `the_lock_a_core_write_holds_is_the_lock_a_flush_takes` also calls `context_of` in a test and can race with them. It may be the cause of `2026-11-25-the-lock-a-core-write-holds-is-the-lock-a-flush-takes-failed`.

**Tests added:** none.

**Resume:** change `open_ctx` to hand `cwd` to `open_ctx_with` as a value. Then drop the scratch tests' lock and run `cargo test --lib cli::boxes` 20 times.
