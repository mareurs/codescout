---
kind: entry
status: fixed
title: open_ctx sets LIBRARIAN_CWD on the process, so two in-process callers of the doc door race and one writes into the other's checkout
anchors:
- src/cli/mod.rs#open_ctx sha256:25c45aa1c45b4affc7a67e13f8d98c4ae5c82004a6e487671c56b55d5466c378
closed: 2026-12-08
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:b6c335ee-fe22-46c4-988b-3d13ea5b4cdd'
- '2026-12-07 open -> done codescout:932ac8e9-8d09-4045-a04b-882f544e2e6a'
- '2026-12-08 done -> fixed codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
status_since: 2026-12-08
---

**Summary:** `crate::cli::open_ctx` (`src/cli/mod.rs:79`) passes `--project` on by `std::env::set_var("LIBRARIAN_CWD", p)`, then reads it back through `LibrarianEnv::from_env()`. In one process, two concurrent callers of `write::context_of` (every core write: `add`, `promote`, `end`, `supersede`, `reaffirm`, the rewrite verbs, `find --meaning`) race on that one variable. The loser's door resolves the winner's checkout. The CLI runs one command per process, so production is not affected. The lib test suite runs such tests in parallel.

**Symptom:** `cli::boxes::scratch::tests::promote_writes_the_full_entry_and_marks_the_source_promoted` failed once in four full `cargo test --lib cli::boxes` runs (branch `feat/scratch-box-20261129`, before its tests were serialized). The output was `NOT DONE — the entry cannot be created: entry_kind "ruling" is not declared in the collection readme ...; fix each problem named (box `k` declares entry_kinds: finding)`. Its own checkout's `k` declares `ruling, note`. `finding` is the readme of the concurrent test `a_refused_promote_leaves_the_source_byte_identical`, in another temp checkout.

**Reproduction:** run two tokio tests at once, each calling `write::add` on a different temp checkout that holds a box of the same key with different `entry_kinds`. About 1 in 4 full runs of `cli::boxes` failed.

**Root cause:** the process environment is shared state. `set_var` in one task and `from_env` in another interleave. Rule A of `docs/conventions/test-env-isolation.md` applies to production code here too: pass `cwd` as a value (`LibrarianEnv { cwd: Some(p), ..LibrarianEnv::from_env() }` into `open_ctx_with`) instead of through the environment. First check `src/cli/doc.rs:154` (`run_find` calls `LibrarianEnv::from_env()` itself, and may rely on the variable being set).

**Evidence:** the failing output above. The text of `open_ctx` at `src/cli/mod.rs:79-84`.

**Fix:** Done 2026-12-07. Changed `open_ctx` (`src/cli/mod.rs`) to set `env.cwd = Some(PathBuf::from(p))` on the local `LibrarianEnv::from_env()` struct and pass it to `open_ctx_with(&env)` instead of calling `std::env::set_var("LIBRARIAN_CWD", p)`. Checked `src/cli/doc.rs:154` (`run_find`): `semantic_search_needs_an_embedder` reads only `env.embed_model` (not `cwd`), so it never relied on `LIBRARIAN_CWD` being mutated. Removed the workaround `DOOR` mutex from `src/cli/boxes/scratch.rs` tests.

**Tests added:** `open_ctx_passes_project_as_value_without_mutating_process_env` (`src/cli/mod.rs`), which runs two `open_ctx` calls concurrently via `tokio::join!` on two distinct temp checkouts and verifies each resolves its own `git_root` while `LIBRARIAN_CWD` in the process env stays unchanged.

**Resume:** change `open_ctx` to hand `cwd` to `open_ctx_with` as a value. Then drop the scratch tests' lock and run `cargo test --lib cli::boxes` 20 times.

## Closed

Verified 2026-12-08: the fix commit is in HEAD and its regression tests pass (scripts/with-slot.sh cargo test --lib: 67 passed, 0 failed).
