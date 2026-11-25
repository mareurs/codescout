# semantic_search in a worktree with no delta: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In a linked worktree with no delta index, one `semantic_search` call returns ranked results from the main index, with the worktree's changed files excluded and a note that says so.

**Architecture:** A new pure-ish function derives the changed set with `git2` (in process, no shell, no timeout needed). The `NotIndexed` branch of `SemanticSearch::call` uses it to query main with `exclude_paths`. Any failure keeps today's empty result plus hint.

**Tech Stack:** Rust, `git2`, the existing `RetrievalClient::search_code`, `SearchOpts.exclude_paths`.

**Spec:** `docs/superpowers/specs/2026-11-25-worktree-semantic-search-without-delta-design.md`

## Global Constraints

- `semantic_search` stays read-only. It must never write a delta or a sidecar.
- The `Healthy` and `Suspect` states and `dirty_paths` (`src/retrieval/drift.rs`) do not change. `Healthy` output must stay byte-identical.
- The response must say the exclusion is "approximate" and name `index(action="build")`.
- Agent-facing text states the current situation only: no "was", "formerly", "no longer".
- Run `./scripts/gate.sh` once at integration. Per task, run targeted tests: `scripts/with-slot.sh cargo test <name>`.

## Review Focus

- Main has no indexed chunks: the old hint must stay. An empty page plus an "approximate" note would mislead.
- A file deleted in the worktree: it must be in the excluded set.
- A file renamed in the worktree: old and new path must both be excluded.
- Main's sidecar has an empty `last_indexed_commit` (non-git or never recorded): old hint, no error.
- A very large change set (builder's call, flagged): above `MAX_APPROX_EXCLUDED = 500` paths, keep the old hint. Reason: a huge exclusion list ships to the store on every query, and main's results are mostly stale then.

---

### Task 1: Derive the approximate changed set

**Files:**
- Create: `src/retrieval/worktree_changes.rs`
- Modify: `src/retrieval/mod.rs` (add `pub mod worktree_changes;`)

**Interfaces:**
- Produces: `pub const MAX_APPROX_EXCLUDED: usize = 500;`
- Produces: `pub fn approximate_changed_paths(main_repo: &Path, worktree_root: &Path) -> Option<Vec<String>>`. Sorted, repo-relative, `/`-separated. `None` on any failure or when the set exceeds `MAX_APPROX_EXCLUDED`.

- [ ] **Step 1: Write failing tests in the same file (`#[cfg(test)] mod tests`).** Build a real repo with `git2` in a tempdir, commit, write the sidecar with `write_index_state(main)` (`src/retrieval/index_state.rs`), then `git worktree add`-equivalent (reuse `linked_worktree_layout` in `src/tools/semantic/worktree_store_tests.rs`, or copy its approach). Tests, by name:
  - `edited_and_untracked_files_are_in_the_set`: edit `a.rs`, add untracked `new.rs`, leave `b.rs` → set is `["a.rs", "new.rs"]`.
  - `a_deleted_file_is_in_the_set`: delete `b.rs` → contains `"b.rs"`.
  - `a_renamed_file_lists_both_paths`: rename `a.rs` to `c.rs` → contains `"a.rs"` and `"c.rs"`.
  - `a_commit_made_in_the_worktree_after_the_indexed_commit_counts`: commit an edit in the worktree → still in the set.
  - `an_empty_last_indexed_commit_gives_none`: sidecar with `last_indexed_commit: ""` → `None`.
  - `an_unresolvable_commit_gives_none`: sidecar with a made-up 40-hex oid → `None`.
  - `a_set_over_the_cap_gives_none`: write `MAX_APPROX_EXCLUDED + 1` untracked files → `None`; exactly the cap → `Some`.
  - `ignored_files_are_not_in_the_set`: a file matched by `.gitignore` is absent.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test -p codescout worktree_changes` → FAIL (module missing).
- [ ] **Step 3: Implement `approximate_changed_paths`.** Read `read_index_state(main_repo)?.last_indexed_commit`; empty → `None`. Open `git2::Repository::discover(worktree_root)`, find the commit, take its tree, call `diff_tree_to_workdir_with_index` with `include_untracked(true)` and `recurse_untracked_dirs(true)`. Do not call `find_similar`, so a rename lists both paths. Collect `old_file` and `new_file` paths of every delta, dedup into a `BTreeSet`, return `None` if it exceeds the cap.
- [ ] **Step 4: Run the same command** → PASS.
- [ ] **Step 5: Commit** only these files: `git commit -m "feat(retrieval): approximate changed paths of a worktree against main's indexed commit" -- src/retrieval/worktree_changes.rs src/retrieval/mod.rs`

### Task 2: Query main in the `NotIndexed` branch

**Files:**
- Modify: `src/tools/semantic/semantic_search.rs` (the `NotIndexed` early return near line 826; new note function near `worktree_no_index_hint`; tests in `worktree_search_tests`)
- Test: `src/tools/semantic/worktree_store_tests.rs` (uses a real sqlite store)

**Interfaces:**
- Consumes: `approximate_changed_paths` from Task 1.
- Produces: `pub(crate) fn worktree_approximate_note(excluded: usize) -> String`, and a response key `approximate_note` (same style as `drift_note`).

- [ ] **Step 1: Write failing tests.**
  - In `worktree_search_tests`: `approximate_note_names_the_count_the_word_approximate_and_the_build_call` (asserts the text contains the number, `approximate` and `index(action="build")`).
  - In `worktree_store_tests.rs` (follow `a_worktree_client_sees_the_main_checkouts_chunks`):
    - `a_worktree_without_a_delta_serves_main_minus_its_changed_files`: seed main chunks for `a.rs` and `b.rs`, edit `a.rs` in the worktree, call `SemanticSearch` from the worktree → results contain `b.rs`, not `a.rs`; response has `approximate_note`; no `hint`.
    - `a_worktree_without_a_delta_and_without_main_chunks_keeps_the_old_hint`.
    - `a_failed_change_derivation_keeps_the_old_hint_and_empty_results` (sidecar commit empty).
    - `a_healthy_worktree_response_has_no_approximate_note`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test -p codescout worktree_without_a_delta` → FAIL.
- [ ] **Step 3: Implement.** In the `NotIndexed` arm, before the hint return: if `client.project_has_chunks(&collection, &main_project_id)` is true and `approximate_changed_paths(&main_repo, &worktree_root)` is `Some(paths)`, run `client.search_code(&main_project_id, query, opts)` with `opts.exclude_paths = paths`, then apply offset and score stamping and `limit_note` exactly as the `Healthy` path does, set `out["approximate_note"]`, and return. Otherwise fall through to today's hint. Reuse the existing error mapping with `classify_search_error`. Extract the shared response assembly if it removes duplication, but keep `Healthy` output unchanged.
- [ ] **Step 4: Run the same command, plus** `scripts/with-slot.sh cargo test -p codescout worktree_search_tests` → PASS.
- [ ] **Step 5: Commit** with an explicit pathspec for the two files.

### Task 3: Docs and hint text

**Files:**
- Modify: `src/tools/semantic/semantic_search.rs` (`worktree_no_index_hint` text)
- Modify: `docs/manual/src/concepts/worktree-delta-search.md` (§ "Can I use this today?", § "What this does not cover yet")
- Modify: `CHANGELOG.md` (under `[Unreleased]`)

- [ ] **Step 1:** Update `worktree_no_index_hint` so it states the current case: it appears when main holds no chunks or the changed set cannot be derived. Keep the existing test `worktree_hint_names_the_delta_project_and_both_exits` green.
- [ ] **Step 2:** Update the manual: without a delta, `semantic_search` serves main's index minus the changed files and adds `approximate_note`; `index(action="build")` makes it exact. Document `approximate_note` next to `drift_note`.
- [ ] **Step 3:** Add one CHANGELOG line. Review `src/prompts/README.md` § Surfaces: the response shape changed, so check whether `source.md` or `builders.rs` mention the no-index hint (`grep -n "No index for worktree\|not yet indexed" src/prompts`). Edit only if they do.
- [ ] **Step 4:** Run `./scripts/gate.sh` once. Expected: green.
- [ ] **Step 5: Commit** with an explicit pathspec.
