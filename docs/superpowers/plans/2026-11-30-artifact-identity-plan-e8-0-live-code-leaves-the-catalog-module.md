# E8-0: live code leaves the catalog module Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move every item that live code needs out of `src/librarian/catalog/`, with no behaviour change and no deletion, so every later E8 slice only deletes.

**Architecture:** A new module `src/librarian/text/` takes the text grammars and the text halves of `augmentation.rs`, `dual_write.rs` and `cite_text.rs`; `rekey.rs` moves whole. `derived/chunk.rs` takes the chunk builder and `ChunkHit`; `preview/row.rs` takes `ArtifactRow`; `derived_vectors.rs` takes the vector backend selector. The database half of each split file stays where it is and imports the moved items from the new home. A guard test pins the boundary.

**Tech Stack:** Rust; `git mv` so history follows; `cargo` only through `scripts/with-slot.sh`.

**Spec:** `docs/superpowers/plans/2026-11-30-artifact-identity-plan-e8-roadmap-the-old-catalog-is-deleted.md` (slice E8-0); `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`.

## Global Constraints

- No behaviour change: no refusal text, tool response, hint, schema or on-disk byte changes. A diff that changes a string literal outside an `use` path is a defect unless a task says so.
- Nothing is deleted: every function, struct, constant and test that exists before a task exists after it, in its new home or its old one. `git diff --stat` shows deletions equal to additions, apart from `use` lines and module declarations.
- An item is **database code** when its signature names `Catalog`, `rusqlite`, `Connection` or `Transaction`. Database code stays in `catalog/` in this slice, even when live code calls it. The live callers are listed in the roadmap (E8-1 ports them): `cite_text::grammar_form_of`, `augmentation::resolve_cite_ref`, `augmentation::allocate_entry_id*`, `artifact::get`, `dual_write::commit_after_file_write`.
- Stays where it is until E8-5 or E8-6 (do not touch): `AugmentationRow`, `AUGMENTATION_COLUMNS`, `row_from_sql` (both), `cutover/*`, `derived/diff.rs`, `derived/old_catalog.rs` (including `scope_of` and `Scope`, decision H1 of the roadmap), `cli/derive_shadow.rs`.
- `git mv` a whole file; for a split, cut the items with their doc comments and their tests that exercise only them. A moved item's tests move with it.
- No backward compatibility (D11): do not leave `pub use` re-exports at the old path. The compiler finds every site.
- Run `cargo` only through `scripts/with-slot.sh`; `git checkout -- Cargo.lock` after cargo runs; commit by pathspec after staging the same paths (`git add <paths>`, then `git commit -m ... -- <same paths>`). Work in the worktree `.worktrees/e8-0-live-code-leaves-catalog-20261130`, and pass `workspace=<that absolute path>` on every codescout tool call.
- Revert unrelated rustfmt churn. Run rustfmt directly on exactly the files you touch if `fmt-mine` refuses them as UNKNOWN ownership.

## Review Focus

- An item moved without its test, or a test left behind that no longer compiles against the old path: every moved item's tests are counted before and after (report both numbers).
- A split that takes a database-signature item along: the new module must not import `rusqlite`, `Catalog` or `crate::librarian::catalog`.
- A `#[cfg(feature = "server-stack")]` or `#[cfg(test)]` item moved without its attribute: build and test under `--no-default-features` and under default features.
- An import cycle between `text/` and `catalog/`: the dependency points one way, from `catalog/` (database halves) to `text/`.
- A moved text item that quietly changed: compare the moved bodies byte for byte against the old file with `git diff --color-moved` and report any difference beyond paths.

---

### Task 1: the boundary guard and the grammar files

**Files:**
- Create: `src/librarian/text/mod.rs`, `src/librarian/catalog_boundary_tests.rs` (declared `#[cfg(test)] mod catalog_boundary_tests;` in `src/librarian/mod.rs`)
- Move (`git mv`): `src/librarian/catalog/event_text.rs` to `src/librarian/text/event_text.rs`; `src/librarian/catalog/link_text.rs` to `src/librarian/text/link_text.rs`
- Modify: `src/librarian/mod.rs` (`pub mod text;`), `src/librarian/catalog/mod.rs` (drop the two `mod` lines), every importer of `catalog::event_text` and `catalog::link_text` (about 30 files; `cutover/*` included)

**Interfaces:**
- Produces: `crate::librarian::text::event_text`, `crate::librarian::text::link_text` (same items, same visibility). `catalog_boundary_tests::MOVED: &[(&str, &str)]`, a list of `(kind and name, destination file)` pairs, for example `("fn home_lines", "src/librarian/text/event_text.rs")`, that Tasks 2-4 extend. A definition line is a line that matches `^\s*pub(\([a-z]+\))?\s+(async\s+)?<kind and name>\b` (the repository already depends on `regex`).

- [ ] **Step 1: Write the failing guard** in `catalog_boundary_tests.rs`: `fn moved_items_are_defined_outside_the_catalog_directory()`. For each `(kind and name, destination)` in `MOVED`, it reads every `.rs` file under `src/librarian/catalog/` and asserts none has a definition line for it; it reads `destination` and asserts exactly one definition line is present. The guard skips its own file. `MOVED` starts with `("fn home_lines", "src/librarian/text/event_text.rs")`, `("fn splice_under_home", "src/librarian/text/event_text.rs")`, `("fn render_event_section", "src/librarian/text/event_text.rs")`, `("fn splice_relation", "src/librarian/text/link_text.rs")` and `("fn label_for_rel", "src/librarian/text/link_text.rs")`. The second guard, `the_text_module_imports_nothing_from_the_catalog`, is NOT part of this task: `event_text.rs:542` calls `catalog::augmentation::raw_declared_prefixes`, which moves in Task 2, so the second guard would fail here for a reason this task cannot fix. Leave that one import as `crate::librarian::catalog::augmentation::raw_declared_prefixes`; Task 2 repoints it.
- [ ] **Step 2: Run it and see it fail:** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib catalog_boundary`. Expected: FAIL, naming `home_lines` as still defined under `catalog/` (and the destination file missing).
- [ ] **Step 3: Move the two files** with `git mv`, add `pub mod text;` and `text/mod.rs` (`pub mod event_text; pub mod link_text;`), then replace `catalog::event_text` by `text::event_text` and `catalog::link_text` by `text::link_text` at every site until `cargo check --workspace --all-targets` is clean. `link_text.rs` imports `event_text::{home_lines, splice_under_home}`: its import becomes `crate::librarian::text::event_text`.
- [ ] **Step 4: Run** the guard (PASS), then `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib -- text:: derived:: cutover:: tools::event_create tools::link tools::timeline tools::graph tools::state_at`. Expected: PASS with the same test counts as before (record both).
- [ ] **Step 5: Commit** `refactor(librarian): the event and link grammar files leave the catalog module`.

### Task 2: the entry-section text, the twin-write text, the cite text and rekey

**Files:**
- Create: `src/librarian/text/entry_section.rs`, `src/librarian/text/twin_write.rs`, `src/librarian/text/cites.rs`
- Move: `src/librarian/catalog/rekey.rs` to `src/librarian/text/rekey.rs`
- Modify: `src/librarian/catalog/augmentation.rs`, `dual_write.rs`, `cite_text.rs` (cut the moved items; import them back from `text` where the database half still needs them), `src/librarian/text/mod.rs`, every importer (`tools/append_entry_derived.rs`, `tools/event_create*.rs`, `tools/rekey_prefix.rs`, `tools/doc_ref.rs`, `entry_alloc.rs`, `util.rs`, `tools/doctor.rs`, `indexer.rs`, `lifecycle/*`, `cutover/*`, tests)

**Interfaces:**
- Consumes: Task 1's `text/` module and `MOVED`.
- Produces: the items below under `crate::librarian::text::{entry_section, twin_write, cites, rekey}` with unchanged signatures and visibility. The rule for what moves: an item moves when its signature names none of `Catalog`, `rusqlite`, `Connection`, `Transaction`, and either non-test code outside `catalog/` and `cutover/` imports it or a moved item calls it. Known to move (verified by reading imports): from `augmentation.rs` `PendingSection`, `PendingIndexRow`, `RowAnchor`, `splice_pending_section`, `render_pending_section`, `body_entry_heading_level`, `body_claimed_indices`, `entry_high_water_key`, `ENTRY_HIGH_WATER_PREFIX`, `ENTRY_PREFIX_KEY`, `EXTERNAL_PREFIX_KEY`, `SHARED_ENTRY_PREFIXES`, `raw_declared_prefixes`, `declared_prefixes_from_frontmatter`, `declared_external_prefixes`, `claimed_prefixes`, `ledger_key_note`, `next_index`; from `dual_write.rs` `TwinWrite`, `TwinWhat`, `document_label`, `without_path`, `with_sentence`, `frontmatter_mark`, `mark_in`, `find_unrecorded_section`, `entry_text`, `entry_write_failed`, `without_validity_stamp`, `heading_number`; from `cite_text.rs` `CITES_LABEL`, `cites_line`, `with_cites`. Known to stay (database code): `augmentation::{upsert, get, get_by_conn, allocate_entry_id, allocate_entry_id_with_cites, resolve_cite_ref, list_all_ids, get_batch, AllocateOutcome, prefix_owners_*, refuse_taken_prefixes*}` (check each signature; move any that name no database type and are imported by live code), `dual_write::{FileWrite, record_written_file, write_entry_into_ledger, commit_after_file_write, restore_section_after_failed_commit, RetryRule, SectionRollback}`, `cite_text::{grammar_form_of, chosen_rows_under, rows_under, target_of, population_of, repository_root, pointed_git_dir, another_repository_refusal, RowUnder}`.

- [ ] **Step 1: Extend the guard** (failing first). Add to `MOVED` one `(kind and name, destination)` per item above, with the destination file of its new module (`entry_section.rs`, `twin_write.rs`, `cites.rs`); for `rekey.rs` add `("enum RekeyMode", "src/librarian/text/rekey.rs")`, `("struct RekeyReport", "src/librarian/text/rekey.rs")`, `("fn retarget_token", "src/librarian/text/rekey.rs")`, `("fn rekey_ledger_text", "src/librarian/text/rekey.rs")` and `("fn rekey_sidecar", "src/librarian/text/rekey.rs")`. Also add the second test here, `fn the_text_module_imports_nothing_from_the_catalog()`: it asserts no file under `src/librarian/text/` contains `rusqlite`, `librarian::catalog` or `super::Catalog` (it fails first on `event_text.rs`, which still imports `raw_declared_prefixes` from `catalog::augmentation`; repoint that import to `text::entry_section` when the item moves). Run the guard. Expected: FAIL naming each item still under `catalog/`.
- [ ] **Step 2: Move in this order**, compiling after each file: (a) the `augmentation.rs` items to `text/entry_section.rs`; (b) the `dual_write.rs` items to `text/twin_write.rs`; (c) the `cite_text.rs` items to `text/cites.rs`; (d) `git mv` `rekey.rs` to `text/rekey.rs`. The three database halves import the moved items from `crate::librarian::text::...`; `text/` imports nothing from `catalog/` (the cycle `augmentation` to `cite_text` to `dual_write` to `augmentation` is what the split removes). `cargo check --workspace --all-targets` clean after each.
- [ ] **Step 3: Verify the bodies.** `git diff --color-moved=dimmed-zebra -M HEAD` over the task: moved blocks carry no change beyond `use` paths and `super::` to `crate::` rewrites. Report any other difference.
- [ ] **Step 4: Run** the guard (PASS), `the_text_module_imports_nothing_from_the_catalog` (PASS), then `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib -- text:: catalog:: tools::append_entry tools::event_create tools::rekey_prefix tools::doc_ref entry_alloc`. Expected: PASS; the sum of tests in `catalog::` and `text::` equals the old `catalog::` count for these files (report both).
- [ ] **Step 5: Commit** `refactor(librarian): the entry-section, twin-write and cite text and rekey leave the catalog module`.

### Task 3: the chunk builder, `ChunkHit` and `ArtifactRow`

**Files:**
- Create: `src/librarian/derived/chunk.rs` (declared in `derived/mod.rs`), `src/librarian/preview/row.rs` (declared in `preview/mod.rs`)
- Modify: `src/librarian/catalog/chunk.rs`, `find.rs`, `artifact.rs` (cut the moved items; import them back), `derived/build.rs`, `derived/incremental.rs`, `derived/query.rs`, `embedding.rs`, `tools/reindex_derived.rs`, `tools/find_semantic_derived.rs`, `tools/find.rs`, `tools/get_derived.rs`, `tools/find_derived.rs`, `preview/{default,memory,mod,plan,spec}.rs`, `cutover/testkit.rs`, tests

**Interfaces:**
- Consumes: Task 1's guard.
- Produces: `crate::librarian::derived::chunk::{ChunkRow, build_chunks, build_single_chunk, embed_input_hash, ChunkGrain, ChunkHit, K_CAP}` and `crate::librarian::preview::row::{ArtifactRow, TestArtifactRowBuilder}` (the builder keeps its `#[cfg(test)]`). Rule: `ChunkGrain` moves only if `build_chunks` or `build_single_chunk` takes it in its signature or a moved item uses it; otherwise it stays with `indexer.rs` callers. Database items stay: `replace_chunks`, `chunks_for`, `embedded_input_hashes`, `mark_embedded`, `rows_by_chunk_ids`, `find`, `count_matching`, `catalog_summary`, `find_by_ids*`, `semantic_find`, `SemanticHit`, `SemanticPage`, `row_from_sql`.

- [ ] **Step 1: Extend the guard** (failing first) with `("struct ChunkRow", "src/librarian/derived/chunk.rs")`, `("fn build_chunks", "src/librarian/derived/chunk.rs")`, `("fn build_single_chunk", "src/librarian/derived/chunk.rs")`, `("fn embed_input_hash", "src/librarian/derived/chunk.rs")`, `("struct ChunkHit", "src/librarian/derived/chunk.rs")`, `("const K_CAP", "src/librarian/derived/chunk.rs")` and `("struct ArtifactRow", "src/librarian/preview/row.rs")`. Run it: FAIL.
- [ ] **Step 2: Move** the chunk items (with their tests) to `derived/chunk.rs`, `ChunkHit` and `K_CAP` to the same file, `ArtifactRow` and `TestArtifactRowBuilder` to `preview/row.rs`. `row_from_sql` in `catalog/artifact.rs` imports `ArtifactRow` from `crate::librarian::preview::row`. `derived/` and `preview/` must not import `crate::librarian::catalog`.
- [ ] **Step 3: Check the derived build** still sees the same chunk bytes: run the existing derived chunk tests and `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib -- derived:: preview:: catalog::chunk catalog::artifact tools::get_derived tools::find tools::reindex_derived`. Expected: PASS, same counts.
- [ ] **Step 4: Build under both feature sets:** `cargo check --workspace --all-targets --no-default-features` and `--features local-embed`. Expected: clean.
- [ ] **Step 5: Commit** `refactor(librarian): the chunk builder, ChunkHit and ArtifactRow leave the catalog module`.

### Task 4: the vector backend selector, and integrate

**Files:**
- Modify: `src/librarian/artifact_store.rs` (cut the selector items), `src/librarian/derived_vectors.rs` (receive them), `src/librarian/derived_vectors_qdrant.rs`, `src/librarian/tools/reindex_derived.rs`, `src/cli/backfill_chunks.rs`, `src/librarian/mod.rs`
- Modify: `.codescout/memories/artifact-identity-state.md` (E8-0 STATE paragraph)

**Interfaces:**
- Produces: `crate::librarian::derived_vectors::{ArtifactBackend, BACKEND_ENV, ARTIFACT_COLLECTION_PREFIX, artifact_collection_name, UPSERT_BATCH}` with unchanged signatures, `#[cfg]` attributes and behaviour. `ArtifactVectorStore`, `QdrantArtifactStore`, `SqliteVecArtifactStore`, `ChunkVector`, `RetiredCollection`, `upsert_in_batches` and `test_support::InMemoryArtifactStore` stay in `artifact_store.rs` (E8-1 deletes them).

- [ ] **Step 1: Extend the guard** (failing first). The guard only watches `catalog/`, and these items sit in `artifact_store.rs`, so first add a second assertion to `moved_items_are_defined_outside_the_catalog_directory`'s sibling test, `fn the_vector_backend_selector_is_defined_in_derived_vectors()`: for `("enum ArtifactBackend"`, `"const BACKEND_ENV"`, `"const ARTIFACT_COLLECTION_PREFIX"`, `"fn artifact_collection_name"`, `"const UPSERT_BATCH")` it asserts exactly one definition line in `src/librarian/derived_vectors.rs` and none in `src/librarian/artifact_store.rs`. Run: FAIL.
- [ ] **Step 2: Move** `ArtifactBackend` (with its `resolve` and its `#[cfg(feature = "server-stack")]` arms), `BACKEND_ENV`, `ARTIFACT_COLLECTION_PREFIX`, `artifact_collection_name` and `UPSERT_BATCH`. `artifact_store.rs` imports them from `derived_vectors`. Do not touch the startup order in `librarian/mod.rs` (decoupling `derived_vectors` from `artifact_store` is E8-1).
- [ ] **Step 3: Run the lean and default builds and the targeted tests:** `cargo check --workspace --all-targets --no-default-features`, `--features local-embed`; `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib -- derived_vectors artifact_store librarian::tests`. Expected: PASS.
- [ ] **Step 4: Prove both guards bite.** Add the line `pub fn build_chunks() {}` to `src/librarian/catalog/chunk.rs` and run the guard: it goes red naming `build_chunks`. Remove it. Then add `pub const BACKEND_ENV: &str = "";` to `src/librarian/artifact_store.rs` (a definition of `UPSERT_BATCH` there would not compile, because `artifact_store.rs` imports it): `the_vector_backend_selector_is_defined_in_derived_vectors` goes red. Remove it.
- [ ] **Step 5: Commit** `refactor(librarian): the vector backend selector leaves the artifact store`.
- [ ] **Step 6: Integrate.** Rebase onto `experiments`; `git cherry -v` all `+`; run `./scripts/gate.sh` once on the rebased tip (background, about 10 minutes); a red caused by `experiments` is proven with a baseline worktree of `experiments` alone. Add an E8-0 STATE paragraph to `.codescout/memories/artifact-identity-state.md` (what moved, the live database callers still on the E8-1 list, the guard test and when it dies: E8-5). No `CHANGELOG.md` entry (no user-visible change). Stop and wait for the operator's word before `git merge --ff-only` in the main checkout.

## Erratum (written after execution, 2026-11-30)

- Task 2: the move rule overrode the "known to stay" list. `SectionRollback`, `restore_section_after_failed_commit`, `twin_rollback_sentence` (called by the moved `TwinWrite::undo`) and `another_repository_refusal` with `neutral_refusal` moved. Also moved, because live code outside `catalog/` imports them: `refuse_undeclared_prefix`, `declared_snapshot_anchor` with `SNAPSHOT_ANCHOR_KEY`, `snapshot_block_range`, `snapshot_block_last_line`, `cite_did_not_resolve`, `cite_is_ambiguous`, `prefix_owners_among`, `claims_an_owned_prefix`, `refuse_taken_prefixes_among`.
- Task 3: `ChunkGrain` stayed in `catalog/chunk.rs` (no moved item uses it); the Produces line is wrong on that.
- Final review: `audit::resolve_actor` was a missed live item. The fix wave moved it to `crate::tools::session_key` and added `fn resolve_actor` to `MOVED`. The guard also asserts that `catalog/` re-exports nothing from the new homes, and the text-imports guard also covers `derived/chunk.rs` and `preview/row.rs`.
