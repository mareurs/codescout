# E8-1b: the derived vectors and the provenance key index stand alone

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make two live consumers independent of the old catalog before E8-1c deletes it: the derived vector factory in `ToolContext`, and the document-key index of `bundled/file-provenance.py`.

**Architecture:** Task 1 builds `ToolContext.derived_vectors` unconditionally, so a failed old artifact-store connect no longer disables derived semantic `find`, `context` and `reindex`. Task 2 gives `key_index` a source that needs no database: the checkout's own file list from git. Both changes leave the old stores in place; E8-1c deletes them.

**Tech Stack:** Rust (`src/librarian/mod.rs`, `src/cli/mod.rs`), Python (`bundled/file-provenance.py`, `tests/test_write_targets_cache.py`, `tests/test_door_write_targets.py`).

**Spec:** `docs/superpowers/plans/2026-11-30-artifact-identity-plan-e8-roadmap-the-old-catalog-is-deleted.md` (slice E8-1; the E8-0 and E8-1 notes under "Found while executing E8-0"); ADR `docs/boxes/knowledge/adr/2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone.md`. The E8-1a plan (`2026-11-30-artifact-identity-plan-e8-1a-the-live-writers-drop-their-old-row.md`) is merged; its ledger named both tasks as E8-1b input.

## Global Constraints

- Run `cargo` only as `TMPDIR=/dev/shm scripts/with-slot.sh cargo ...`, one test filter per call, then `git checkout -- Cargo.lock`.
- Commit by exact names: stage the paths, check `git diff --cached --name-only` in a separate call, then `git commit -m ... -- <paths>`. Never stage a directory or use a blanket flag. End every commit message with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- Agent-facing text states the current situation only: no "was removed", "formerly", "no longer".
- A deleted or rewritten test names its twin or the contract it pinned, in the commit message.
- The guard `the_live_writers_touch_no_old_catalog` (`src/librarian/writers_boundary_tests.rs`) stays green and its `EXEMPT` list stays `[delete.rs]`.
- Do not touch `ctx.artifact_store`, `artifact_store.rs`, `indexer.rs`, `old_row.rs`, `row_upkeep.rs` or the old reindex phase: E8-1c deletes them.

## Review Focus

1. The librarian builds a context and derived semantic search is wired when the configured Qdrant backend cannot connect (Task 1).
2. A `doc` write that names its document by key is attributed when the checkout is not a git repository or `git` is missing: the answer is UNKNOWN, never a crash or a guess (Task 2).
3. A document created in this session and not yet committed resolves by key (Task 2).
4. A tracked document whose file is already deleted still resolves for a `delete` by key (Task 2).
5. A key that two documents of the checkout share, and a copy under `.worktrees/`, name no target (Task 2).

### Task 1: `derived_vectors` no longer depends on the old artifact store

**Files:**
- Modify: `src/librarian/mod.rs` (`build_tool_context_with`, the `artifact_store_present` binding and the `derived_vectors:` field of the returned `ToolContext`, about lines 561-575)
- Test: `src/cli/mod.rs` (beside `open_ctx_yields_checkout`)

**Interfaces:**
- Consumes: `derived_vectors::ProductionDerivedVectors`, `derived_vectors::DerivedVectorsFactory`, `derived_vectors::ArtifactBackend::resolve_with`.
- Produces: `build_tool_context_with` returns `ToolContext { derived_vectors: Some(ProductionDerivedVectors), .. }` for every environment. `artifact_store` keeps its current value and meaning.

- [ ] **Step 1: Write the failing test** `a_qdrant_backend_that_cannot_connect_leaves_the_derived_vectors_wired` in `src/cli/mod.rs`, `#[cfg(not(feature = "server-stack"))]` (there the `Qdrant` arm of the artifact backend always yields `None`; the lean lane runs it). Build a committed checkout as `open_ctx_yields_checkout` does, then write `.codescout/project.toml` with `[librarian]` and `vector_backend = "qdrant"`. Build the context with `build_tool_context_with`. Assert as preconditions that `ArtifactBackend::resolve_with(None, Some(<root>)) == ArtifactBackend::Qdrant` and `ctx.artifact_store.is_none()`. Assert `ctx.derived_vectors.is_some()`. Add a comment that the `server-stack` build takes the same line when the connect fails, and that this test is the lean lane's proof of it.
- [ ] **Step 2: Run it and see it fail.** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --no-default-features --lib a_qdrant_backend_that_cannot_connect` expects a failure on the `derived_vectors.is_some()` assert, not on a precondition. If a precondition fails, the project file was not read (the read door judges it against the project): fix the fixture, not the assert.
- [ ] **Step 3: Implement** in `build_tool_context_with`: set `derived_vectors: Some(Arc::new(derived_vectors::ProductionDerivedVectors) as Arc<dyn derived_vectors::DerivedVectorsFactory>)` and delete the `artifact_store_present` binding. Rewrite the comment above the field: nothing is opened or connected here; each checkout's backend is resolved, and its store reached, at `for_checkout`; a failed old-store connect does not reach it.
- [ ] **Step 4: Run the test and see it pass,** then `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib open_ctx_yields_checkout` and `... cargo test --lib the_live_writers_touch_no_old_catalog`. Then `git checkout -- Cargo.lock`.
- [ ] **Step 5: Commit** `src/librarian/mod.rs` and `src/cli/mod.rs`: `fix(librarian): derived vectors are wired whether or not the old artifact store connected`.

### Task 2: the provenance key index reads the checkout, not the old catalog

**Files:**
- Modify: `bundled/file-provenance.py` (`catalog_live_paths` and `_LIVE` at lines 156-182, `key_index` at 575-593, the docstrings of `catalog_paths`, `catalog_targets`, `key_target`)
- Test: `tests/test_write_targets_cache.py` (the `_key_rows` helper at 338 and the tests that use it; the scan test at 412-420), `tests/test_door_write_targets.py` (three references)

**Interfaces:**
- Consumes: `document_key(rel: str) -> str | None` (unchanged), `key_text`, `checkout_root`.
- Produces: `checkout_markdown_paths(root: Path) -> list[str]`: the absolute, normalised paths of the files of the git checkout at `root` that git lists as tracked or as untracked-and-not-ignored (`git -C <root> ls-files -z --cached --others --exclude-standard`), without a filter on the extension; `[]` on any failure (no `git`, not a repository, non-zero exit, a timeout). `key_index(root: Path) -> dict[str, set[str]]` keeps its signature and result shape and builds from `checkout_markdown_paths`; a path with a `.worktrees` component stays excluded. `catalog_live_paths` and `_LIVE` are deleted. `catalog_paths()` (16-hex id to path) stays unchanged.

- [ ] **Step 1: Write the failing tests** in `tests/test_write_targets_cache.py`. Replace the `catalog_live_paths` monkeypatch in `_key_rows` and in the scan test by a real `git init` repository in `tmp_path` that holds the named files. Keep every existing assertion of the key tests (unique key attributes its path; rekey_prefix; shared or absent key; qualified, uppercase and hex forms; field the action does not read; worktree copy). Add four tests, each named for its contract:
  - `a_document_created_and_not_yet_committed_resolves_by_key` (Review Focus 3)
  - `a_tracked_document_deleted_from_the_working_tree_still_resolves_by_key` (Review Focus 4)
  - `a_checkout_that_is_not_a_git_repository_attributes_nothing` (Review Focus 2; assert no exception)
  - `a_key_index_is_built_once_per_root_in_one_scan` (the `memo` contract of `key_target`: count the `git` invocations through `monkeypatch` on `subprocess.run` in the module)
- [ ] **Step 2: Run them and see them fail.** Run the Python lane's command for these two files (read the Python lane of `scripts/gate.sh` for the interpreter and flags). The new tests fail because `key_index` reads the catalog; the replaced fixtures fail for the same reason.
- [ ] **Step 3: Implement `checkout_markdown_paths(root: Path) -> list[str]`** and rebuild `key_index` on it: join each listed relative path to `root` as passed (not resolved), `os.path.normpath` it, skip any path whose relative parts contain `.worktrees`, key it with `document_key`. Delete `catalog_live_paths` and `_LIVE`. Before choosing the join form, read how the returned paths are compared by their consumer (`scan_provenance` and `owners`) and keep the form that matches; say which in the report.
- [ ] **Step 4: Rewrite the docstrings.** `key_index`: "key -> the paths of the files of the checkout at `root` that hold it", and say why tracked-but-deleted files are listed (a `delete` is attributed after the file is gone). `catalog_paths`: a 16-hex id resolves only while a machine catalog file exists, and a hex id in an old transcript stays UNKNOWN once it is gone. `catalog_targets` and `key_target`: the key path reads the checkout, not a catalog.
- [ ] **Step 5: Run the tests and see them pass,** both files, then the whole Python lane command.
- [ ] **Step 6: Commit** `bundled/file-provenance.py`, `tests/test_write_targets_cache.py`, `tests/test_door_write_targets.py`: `fix(file-provenance): the document key index reads the checkout's files, not the old catalog`. The commit body names each replaced fixture and the contract its new test pins.
