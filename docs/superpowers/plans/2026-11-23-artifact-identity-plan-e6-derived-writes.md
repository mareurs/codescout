---
id: af5196ac4c191ac3
kind: plan
status: draft
title: 'Artifact identity Plan E6: writes on the derived index (E6a door, boxes and anchors; E6b typed actions, doctor, indexer)'
---

# Artifact identity Plan E6: writes on the derived index (E6a door and boxes, E6b typed actions) — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On opted-in checkouts, document writes stop depending on old-catalog rows. E6a moves `doc` `update` and `delete`, `write_anchors` and the box lifecycle writes (including from a linked worktree) onto the derived index and the files. E6b moves `create`, `append_entry`, `event_create`, `link`, `augment`, `update_entry`, the catalog-only doctor checks and the old indexer. Checkouts that have not opted in keep today's behaviour byte for byte.

**Architecture:** The write path gets two arms, as the read path has. The derived arm is taken exactly when the write gate says so (R1). It resolves a key or an id to a `WriteTarget` over the derived index (`resolve_for_write`), edits the file in the session's own checkout, and keeps an existing old row in step without creating, forking or deleting rows it does not own. The old catalog stays the store for typed state that has no file home (events, params, link rows) until E6b: `create` keeps writing its old row through all of E6a, so the typed verbs that still resolve through rows keep working.

**Tech Stack:** Rust, rusqlite, git2, tokio.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`. Decisions D1 to D10 of `docs/research/2026-11-22-artifact-identity-e6-e8-remeasure.md` (id `22da747e854dd556`), with the operator's rulings of 2026-11-23: D6 revised (R10); D5 confirmed with one ledger lock (R9); linked worktrees resolve in the session's own checkout (R3); `create` keeps writing the old row until E6b (R4); an old-catalog-only hex id goes to the old arm (R2); `params` and commit refresh refuse in a worktree and apply in the main checkout (R13). Previous plan: `docs/superpowers/plans/2026-11-22-artifact-identity-plan-e5c-umbrella-status.md` (id `06e3ac12451907c8`). Seam measurements: `docs/research/data/2026-11-23-e6-seams-e6a.md` and `...-e6b.md` (scouts, tree `47cbdba84`). An Opus review of the first draft of this plan (2026-11-23) produced the corrections of this version. Residuals that touch this code: local box `identity-e5-e8`.

**Base:** `integration/identity-e4-e8-20261117` at `47cbdba84` (E1–E5c, gate green).

**Gating:** E6a is built and gated first (Tasks 1 to 6) and is safe to release alone: after E6a an opted-in document still has an old row (from `create` and the indexer), so every verb still on the old resolver works on it. **E6b (Tasks 7 to 14) is outlined here and re-measured against the tree E6a leaves, before its first dispatch**; its resolver and worktree rules are E6a's products.

## Global Constraints

- Opt-in only: the derived arm runs only when the write gate (R1) is open. A checkout that has not opted in, or a context that does not read derived, gets results and old-catalog rows byte-identical to the base.
- The derived arm never reads an old row for key resolution, path, kind or status. Its only old-catalog access is `refresh_old_row_if_present` (R4) and the delete cascade (R6), both limited to a row whose `abs_path` equals the target's.
- Refusals of the derived arm never name `reindex` and never name an absolute path (E4a-R10). Code reused from the old arm that formats an absolute path into a refusal (`update.rs` body-shrink guard, `create.rs` "path exists", `file_written_but_catalog_failed`) uses `rel_path` on the derived arm, and each derived verb has a test `refusals_name_no_absolute_path`. Output names a document by `key` and `rel_path`, never `abs_path`.
- No catalog lock is held across a derived read (`read_fresh`), a file write or a git call (E4a-R20).
- No change to `derived.db`'s schema (`SCHEMA_VERSION` 3) or to the vectors sidecar (`FORMAT_VERSION` 1).
- No new tool parameter (`TOOL_SURFACE_CHAR_BUDGET = 57_574`, `src/server.rs`). New output fields are allowed.
- Every new constant whose name holds CAP, LIMIT, MAX, BUDGET or THRESHOLD carries its `// cap-class:` line. A `#[cfg(test)] mod` sits below every production item of its file. Expected failures are `RecoverableError` (`get_guide("error-handling")`).
- Agent-facing text states the current situation only, with no history words (`src/prompts/README.md`). Bump `ONBOARDING_VERSION` when an onboarding surface changes. Prompt text and memories never write a retired call form with a parenthesis (`prompts::tests::reader_docs_contain_no_retired_call_forms`).
- Targeted tests per commit: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib <filter>`, and **every repo-wide guard test of a file you touch** (E5c lesson: a filtered run missed `every_embed_call_outside_the_seam_is_the_dimension_probe`). Each task's commit must pass `clippy -D warnings` (an item that only a later task uses carries a scoped `#[allow(dead_code)]` that the later task removes). The full gate once at integration; the server-stack clippy by hand when a Qdrant file changed. Never `git add -f`; the SDD workspace is git-ignored scratch.
- Commit by pathspec after `git add` and a read of `git diff --cached`; never `--no-verify`.

## Measured seams (2026-11-23, tree `47cbdba84`; corrections of the Opus review included)

- **Door:** `Artifact::call` (`src/librarian/tools/artifact.rs:623`) runs `doc_ref::resolve_doc_refs` (`doc_ref.rs:87`), which turns a key into a 16-hex old id. It skips the old resolver only for `DERIVED_READ_ACTIONS = ["get","event_list","graph","state_at"]` on a derived checkout (`doc_ref.rs:47`). Every write action goes through `document_id_of(.., KeyUse::Write)` (`cite_text.rs:188,249`), which reads old rows. `write_target_id` returns `None` for `update` and `delete` (`artifact.rs:204-221`); the write-lock decision (`adapter.rs:369`), `preflight` and `guard_worktree_write` (`adapter.rs:499-504`) do not read the resolved id.
- **The verbs re-read the old row by id:** `update.rs:585`, `delete.rs:68`, `lifecycle_anchors.rs:40` call `artifact::get` for `abs_path`, `kind`, `status`, `title`, `owners`, `tags`. `create` resolves no key; it builds the old row itself (`create.rs:590 write_new`, `upsert_and_mint_slug`, `finalize_in_tx`: augmentation params and `worktree::ensure_registration`), plus `refuse_taken_prefixes` and `guard_temp_workspace_write`.
- **`update`** (`update.rs:539`): `worktree::resolve_write_target` (`worktree.rs:239`) forks a shadow row, a `worktree_fork` event and a `worktree_of` link in a worktree session; the row upsert (~`:976`); `augmentation::validate_params_patch` (`:903`) and `merge_params` (`:977`) for `patch.params`; `commit_refresh` (`:1023-1040`); `refuse_taken_prefixes` for `extra` prefix claims (`:640`); the only `field_patch` writer on a body change (`:985-1007`). **`delete`** refuses a main row from a worktree (`delete.rs:78`) and cascades through the old row (`artifact::delete`, FK cascades to events, links, augmentation, `entry_cite`, observations, reservations; then `artifact_store.delete(old id)`).
- **The old catalog's integrity:** `Catalog::open` sets `PRAGMA foreign_keys = ON` (`catalog/mod.rs:784,797,821`). `artifact_link` (`schema.sql:34-35`), `events` (`:79`), `artifact_augmentation` (`:137`) and `entry_reservation` (`catalog/mod.rs:375`) reference the artifact id with `ON DELETE CASCADE`; `abs_path` is `UNIQUE` (`schema.sql:4`). `artifact::upsert` first runs `DELETE FROM artifact WHERE abs_path=? AND id != ?` (cascading), then rewrites `abs_path` on an id conflict (`artifact.rs:137-185`). The old indexer runs only on an explicit `reindex` (`tools/reindex.rs:489`, `librarian/mod.rs:844`) and skips linked worktrees (`indexer.rs:397`).
- **Derived read side to build on:** `derived_checkout` (`tools/mod.rs:179`), `read_fresh` (`get_derived.rs:302`, a broken index refuses through `refuse_unless_recoverable`, `:302-325`), `resolve_for_read` (`doc_ref.rs:377`, returns `ReadResolution::{Checkout(ReadTarget{rel_path,old_id,hex_input}), OldCatalog{id}}`), `old_id_for` (`doc_ref.rs:545`; hashes `<main_root>/<rel>` when the worktree holds no row), `query::{document_at, documents_with_key, is_skipped, skipped_with_key, DocumentRow}`, `written_names`. `CurrentProject.git_root` is the worktree's own root (`current_project.rs:27-31`). The index has no entry-prefix column (`entry_prefix` appears nowhere under `derived/`); doctor's derived scope reads each document's frontmatter from disk (`doctor.rs:5234-5270`). A write is visible to the index lazily, on the next `open_fresh`.
- **Box refusal** (`linked_worktree`, `src/memory/intent/boxes.rs:86`): CLI sites `write.rs` (add `:482`, rewrite `:1130`, supersede `:1356`, reaffirm `:1435`), `promote.rs:179`, `end.rs:236`, `run_verb.rs:374` (batched boxes only), `flush.rs:775`, `pending.rs:239` (sweep), `read.rs:1230` (a READ, `--meaning`); MCP route `tools/memory/intent.rs` `refuse_box_write_in_a_worktree` (`:453`) and `box_root` (`:349`, maps a worktree root to main for reads and writes). `CommitMode::Batched` is read only under `cli/boxes/` (`record.rs:127`, `write.rs:976`, `run_verb.rs:372`, `commit.rs:391`); the MCP route has no notion of batched boxes. Batched records live in `<root>/.codescout/state/batched/` (`batch.rs:4,26`) and `flush` refuses a worktree (`flush.rs:775`). An unbatched `commit: new-entries` add commits on the checkout's own branch (`record.rs:128`).
- `write_anchors` (`lifecycle_anchors.rs:39`, one caller `cli/boxes/door.rs:76 set_anchors`) reads the old row and upserts it. `end.rs:466 catalog_counts` (one caller `end_in`) counts old rows and events of moved files because old ids hash the absolute path. `has_kind("superseded_by")` is called only from the old arms of `get`, `state_at`, `workspace_state_at`.
- E6b facts: no per-ledger file lock exists (the project flock `.codescout/write.lock`, held by the MCP server for the whole `doc` write call, plus a machine-wide SQLite `IMMEDIATE` transaction; MCP and CLI may lock different lock files, `cli/write_lock.rs:11-14`; a second open of the same lock file in one process waits on the first, `write_guard.rs:393,463`); `entry_reservation` is read only by the prose allocator (`augmentation.rs:1951`) and touched by graft, rekey, gc, mv as table maintenance; `event_create` keeps the row and writes a text twin only for a `single_writer: true` document (`event_text::twin_home_refusal`), and no document under `docs/` carries the flag; `link` already writes its relation line into the source file; `augment` shape already has the committed sidecar, only `params` is catalog-only; `event_list` and `get` read events from the file's `## Events` sections on a derived checkout while `state_at`, `graph` and the freshness readers read old rows. The derived arm records no `field_patch` event and creates no row; its only catalog write is the refresh of an existing row at the same path, which fires the `artifact` audit trigger like any row update. The file and git are its record.

## Rulings

- **R1 — Two arms, one gate, one switch.** `derived_writes_open(ctx) -> Result<Option<&CurrentProject>>` (new, `tools/mod.rs`) returns `Some` iff `derived_checkout(ctx)` is `Some` and the environment variable `CODESCOUT_DERIVED_WRITES` is not `0` (the rollback switch; read once, at server start or per CLI process, into a `ToolContext` field, never from the environment per call and never set in a test). If the opt-in check itself errors on a checkout that has not shown an opt-in (git cannot read `HEAD` or `.gitignore`), the write reads that as "not opted in" and takes the old arm, as today. If the gate is open and the index cannot be read (`read_fresh` fails), the derived arm **refuses**, leaves the file unchanged and never falls back: a fallback would mix stores. Cost if wrong: a broken index blocks writes on an opted-in checkout until it is repaired or `CODESCOUT_DERIVED_WRITES=0` is set.
- **R2 — Door skip, and the old arm for what the index does not hold.** `DERIVED_WRITE_ACTIONS` (new, `doc_ref.rs`) lists the actions whose verb has a derived arm (Task 2 adds `update`, Task 3 `delete`, E6b the rest). When the gate is open, `resolve_doc_refs` leaves their key fields as typed and the verb calls `resolve_for_write` with the original text (a key, `[[repo/key]]` or a hex id). `resolve_for_write` returns `WriteResolution::Derived(WriteTarget)` for a document the index holds, including a keyless one (`WriteTarget.key` is an `Option`; the verb names such a document by `rel_path` only), refuses for a shared key, a deleted working-tree file, a file on disk the index does not hold (git-ignored, symlink, non-UTF-8) and a key outside the key space, and returns `WriteResolution::OldArm` for a hex id that only the old catalog holds (another umbrella member, a sibling linked worktree's row, or a document outside the key space that has a row): the verb then runs its old arm unchanged, as reads do under E4a-R18.
- **R3 — A linked worktree resolves in its own checkout and forks nothing.** `WriteTarget.abs_path = project.git_root.join(rel_path)`; the derived arm skips `worktree::resolve_write_target`: no shadow row, no `worktree_fork` event, no `worktree_of` link. Git tracks the branch relationship. Old-arm verbs (E6b not yet done) still fork in a worktree session; the two models coexist during E6a. A document that already has a pre-E6a shadow row: `update` edits the worktree file and refreshes the shadow (its `abs_path` equals the target's); `delete` removes the shadow. Cost if wrong: catalog-only state (params, events) is no longer isolated between a worktree and main for derived writes.
- **R4 — `create` keeps its old row through E6a; E6a keeps rows in step.** `create` is not touched in E6a. The derived `update` and `write_anchors` call `refresh_old_row_if_present(ctx, &WriteTarget)` (new, `tools/old_row.rs`): one `UPDATE` of `status`, `title`, `owners`, `tags`, `file_sha256`, `file_mtime`, `updated_at` on the row whose `abs_path` equals `WriteTarget.abs_path`, if one exists. It never inserts, never touches a row at another path (in a worktree session, never the main checkout's row), and never deletes. This keeps doctor's `row_behind_file` quiet and the old-path answers of mixed umbrellas fresh. In E6b, `ensure_old_row` (Task 7) is the only place a row is created for a derived write, and it follows the old arm's invariants: insert only (`artifact::insert_new`, never `upsert`), the id and `abs_path` pair the old arm would write for that session (the worktree path plus `ensure_registration` in a worktree), never a row whose id is the main path's hash from a worktree.
- **R5 — `field_patch`.** The derived arm of `update` writes no `field_patch` event on a body change (D4). The old arm keeps writing it. A caller-written `field_patch` typed event (`event_create`) stays. The default `parent_event_id` of the next event, `get`'s old arm and delete's dry-run `has_events` change only where events are read from files.
- **R6 — `delete` on a derived checkout** removes the file, then removes the old row **only if its `abs_path` equals `WriteTarget.abs_path`** (the existing cascade: events, links, params), then the vectors of that row's id, and answers `{key, rel_path, deleted, vectors_deleted}` without `abs_path`. In a linked-worktree session it never removes the main checkout's row, its cascade or its vectors (`old_id_for` would name the main path's hash). A dry run reports the cascades of the row it would remove. Cost if wrong: a row left behind for a deleted file (doctor reports it) instead of a lost history.
- **R7 — Box writes in a worktree.** When the gate is open, the refusal is lifted for unbatched boxes at the CLI sites (`add`, `now`/`edit`/`close`, `supersede`, `reaffirm`, `promote`, `end`) and on the MCP route (`refuse_box_write_in_a_worktree`; `box_root` maps to the session root, which also moves box reads in a worktree to the worktree's own folder, as the derived `doc` reads already resolve in the worktree's index). The MCP route learns whether a box is batched through `load_collection`. A **batched** box keeps the refusal on both routes (its pending records live in the checkout's state directory and only the main checkout flushes), as do `flush`, the `pending` sweep, the batched `run_verb` and the `--meaning` read. An unbatched `commit: new-entries` add made in a worktree commits on the worktree's branch; this is accepted and stated in the guide. Cost if wrong: a batched box needs a later slice.
- **R8 — `box end` on a derived checkout** drops the old-row count and the reindex step. It keeps one count: moved files whose old id (the hash of the old path) holds typed events, and lists their old ids with one sentence saying the typed events stay under the id of the old path and that no step on this checkout carries them to the new path yet. It names no `doc(graft)` step: `graft` refuses without an old row at the new path, nothing creates that row once the reindex step is gone, and `ensure_old_row` (Task 7) is the one creator of rows for derived writes. Task 7 or a later slice may bring a graft step back (the test `doc_graft_from_the_old_id_to_the_new_path_refuses_on_a_derived_checkout` fails when it becomes possible). The JSON carries `typed_events` and `kept_under_old_id: [{path, old_id, new_id}]`. Typed events stay keyed by the old path hash until events have a file home.
- **R9 — Allocator (E6b, operator-confirmed).** `append_entry` on a derived checkout allocates `max(frontmatter mark, body max incl. index rows) + 1` per prefix under one per-checkout lock file `<git_root>/.codescout/ledger.lock` that the MCP and the CLI both take, **always after the project lock** (`.codescout/write.lock`); `entry_reservation` is not read or written there. Orphan adoption is re-specified by the file alone (Task 8). Clones of one repository never shared reservations (`entry_reservation` is keyed by an id that hashes the absolute path), so a cross-clone id collision shows up as a git conflict.
- **R10 — Events (E6b, operator-revised D6).** `event_create` on a derived checkout keeps today's behaviour: it records the row and writes the text twin only for a `single_writer: true` document. It refuses nothing new. A row-only event is visible to `state_at` and not to `event_list` (which reads file sections); the plan records this disagreement as a residual and does not fix it here.
- **R11 — E6b stops the old indexer per checkout only while the whole umbrella reads derived, and only together with the row writes of `create`.** A mixed umbrella's semantic and structured calls answer from the old catalog (E4b2-R9), so an opted-in member must stay indexed there until every member of its umbrellas has opted in. The old indexer runs only on an explicit `reindex` and never indexes linked worktrees, so the plan does not assume rows stay fresh. Cost if wrong: an old-path umbrella answer misses an opted-in member.
- **R12 — `link`, `augment`, `update_entry` (E6b).** `link` keeps its file line (already the home) and writes the `links` row through `ensure_old_row`; `augment` shape keeps its sidecar and `params` stay in the old catalog; `update_entry` keeps the params row. The catalog-only doctor identity checks (`frontmatter_id_*`, `row_behind_file`, `missing_file`, `abs_path_*`, `worktree_scoped_row`) report `not_run` on a derived checkout once its rows stop being maintained.
- **R13 — Catalog-only `update` fields (operator-confirmed).** `patch.params`, the commit-refresh step and `extra` prefix claims have no file home. In the main checkout the derived `update` applies them to the existing row at the target's path and **refuses** when there is none. In a linked worktree it **refuses** and names the main checkout. It never reports `updated: true` for a field it dropped.
- **R14 — Actions that stay on the old resolver after E6a:** `move`, `rekey_prefix`, `gather`, `graft` (hex only), `append_entry`, `event_create`, `link`, `augment`, `update_entry`. They resolve through old rows. After E6a an opted-in document has a row (R4), so they keep working; E6b moves the typed five, and `move`, `rekey_prefix`, `gather` and `graft` stay on rows until E7 and E8.

## Review Focus

1. A write by key to an opted-in document that has no old row → the file changes, no old row appears, and the result names `key` and `rel_path` (Task 2 test `update_by_key_edits_the_file_and_writes_no_old_row`).
2. Two documents share a key, or the file is on disk but git-ignored or outside the key space → the write is refused naming the holders' paths or the reason, the file is untouched, the refusal names no `reindex` and no absolute path (Task 1 tests `a_shared_key_is_refused_naming_each_holder`, `a_file_on_disk_the_index_does_not_hold_is_refused`).
3. A linked-worktree session updates a document → the worktree's file changes, the main checkout's file does not, and no shadow row, `worktree_fork` event or `worktree_of` link is written (Task 2 test `update_in_a_worktree_session_edits_the_worktree_file_and_forks_nothing`).
4. A linked-worktree session deletes a document the main checkout has a row for → the worktree's file goes, and the main row, its events, params and vectors stay (Task 3 test `delete_in_a_worktree_leaves_the_main_row_its_events_params_and_vectors`).
5. A document made by `create` after E6a, then `append_entry`, `event_create`, `link` on it, in the main checkout → still works, because the row exists (Task 2 test `a_typed_write_after_a_create_and_a_derived_update_still_resolves`).

---

## E6a — the door, the boxes and the anchors

### Task 1: The write-key resolver and the write gate

**Files:**
- Create: `src/librarian/tools/write_target.rs`
- Modify: `src/librarian/tools/mod.rs` (module line, `derived_writes_open`)
- Test: `write_target.rs` test module (fixtures `testfixture::{derived_ctx, repo_with_worktree}`, `derived::testkit::{committed_checkout, opted_in, linked_worktree}`)

**Interfaces:**
- Consumes: `derived_checkout`, `read_fresh`, `resolve_for_read`, `query::{document_at, is_skipped}`, `old_id_for`.
- Produces: `pub(crate) struct WriteTarget { pub rel_path: String, pub abs_path: PathBuf, pub key: String, pub row: query::DocumentRow, pub old_id: String }`; `pub(crate) enum WriteResolution { Derived(WriteTarget), OldArm }`; `pub(crate) async fn resolve_for_write(ctx: &ToolContext, project: &CurrentProject, field: &str, text: &str) -> anyhow::Result<WriteResolution>`; `pub(crate) fn derived_writes_open(ctx: &ToolContext) -> anyhow::Result<Option<&CurrentProject>>` (R1).

- [ ] **Step 1: Write the failing tests:** `a_key_resolves_to_its_checkout_path`; `a_hex_id_resolves_to_the_same_target`; `a_shared_key_is_refused_naming_each_holder`; `a_deleted_working_tree_file_is_refused`; `a_file_on_disk_the_index_does_not_hold_is_refused` (git-ignored file, and a symlink); `a_key_outside_the_key_space_is_refused_with_the_reason`; `a_hex_id_only_the_old_catalog_holds_goes_to_the_old_arm` (R2: another umbrella member; a document outside the key space that has a row); `refusals_name_neither_reindex_nor_an_absolute_path`; `a_worktree_session_gets_the_worktrees_own_path` (R3); `a_broken_index_refuses_and_never_falls_back` (R1); `the_rollback_switch_closes_the_gate` (`CODESCOUT_DERIVED_WRITES=0`); `an_opt_in_check_that_errors_closes_the_gate_as_not_opted_in` (R1).
- [ ] **Step 2: Run them** — `… cargo test --lib write_target`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** `resolve_for_write` as `read_fresh` + `resolve_for_read`; map the `OldCatalog` arm to `OldArm` only for a hex input and to a refusal for a key; refuse a `deleted` layer row and a file that is not a regular file (`symlink_metadata`); build `abs_path` from `project.git_root`. The items carry a scoped `#[allow(dead_code)]` that Task 2 removes.
- [ ] **Step 4: Run the tests again** — expected PASS.
- [ ] **Step 5: Commit** — `feat(librarian): a write-key resolver over the derived index and a write gate with a rollback switch (E6a Task 1)`.

### Task 2: `update` takes a derived arm

Two commits: 2a extracts, 2b adds the arm.

**Files:**
- Modify: `src/librarian/tools/update.rs`, `src/librarian/tools/doc_ref.rs` (`DERIVED_WRITE_ACTIONS`, `resolve_doc_refs`), `src/librarian/tools/old_row.rs` (new: `refresh_old_row_if_present`)
- Modify: `src/prompts/guides/librarian.md`, `src/librarian/tools/artifact.rs:509`, `src/prompts/guides/iron-laws-detail.md:268` (the `field_patch` sentence, R5)
- Test: `update.rs`, `write_result_derived_tests.rs`, `doc_ref.rs`, `old_row.rs`

**Interfaces:**
- Consumes: `resolve_for_write`, `derived_writes_open` (Task 1).
- Produces: `doc_ref::DERIVED_WRITE_ACTIONS: [&str; 1] = ["update"]`; in `update.rs` a pure `DocFacts { abs_path, kind, status, title, owners, tags, frontmatter_id: Option<String> }` built either from an `ArtifactRow` (old arm) or from `WriteTarget.row` (derived arm), and the file-edit body that takes `&DocFacts`; `old_row::refresh_old_row_if_present(ctx, &WriteTarget) -> anyhow::Result<bool>` (R4).

- [ ] **Step 1 (2a): the extraction.** No behaviour change: `update::call` builds `DocFacts` from the row and passes it to the extracted body. The existing `update.rs` tests pass unchanged. Commit — `refactor(librarian): update's file-edit body takes the facts it needs, not a catalog row (E6a Task 2a)`.
- [ ] **Step 2 (2b): write the failing tests:** `update_by_key_edits_the_file_and_writes_no_old_row` (Review Focus 1: the old `artifact` table is unchanged for a document with no row); `update_refreshes_the_old_row_at_the_same_path` (status, title, hash move; a row at another path does not); `update_in_a_worktree_session_edits_the_worktree_file_and_forks_nothing` (Review Focus 3: main file byte-equal; no `worktree_fork` event, no `worktree_of` link, no shadow row; the main row is untouched); `a_pre_e6a_shadow_row_is_refreshed_by_a_worktree_update`; `a_body_update_writes_no_field_patch_event_on_a_derived_checkout`; `params_in_a_worktree_update_are_refused_naming_the_main_checkout` and `params_in_a_main_update_apply_to_the_existing_row_and_refuse_without_one` (R13; also commit refresh and `extra` prefix claims); `a_derived_update_that_refuses_leaves_the_file_unchanged`; `a_typed_write_after_a_create_and_a_derived_update_still_resolves` (Review Focus 5); `a_broken_index_refuses_the_update_and_leaves_the_file_unchanged`; `a_hex_id_the_index_does_not_hold_runs_the_old_arm`; `refusals_name_no_absolute_path`; `a_checkout_that_has_not_opted_in_writes_exactly_as_before` (base output and rows, with `CODESCOUT_DERIVED_WRITES=0` as a second run); `a_write_by_key_on_an_opted_in_checkout_reaches_the_verb_unresolved` in `doc_ref.rs`. Rewrite `body_patch_event_emitted_on_body_change` (`update.rs:4268`) to run on a non-opted-in context (the old arm's pin). The existing `a_write_by_a_derived_unique_key_is_refused_while_its_old_rows_are_two_none_or_gone` (~`doc_ref.rs:2167`) pins the old resolver and stays.
- [ ] **Step 3: Run them** — `… cargo test --lib update`, `… doc_ref`, `… write_result_derived`, `… old_row`. Expected: FAIL.
- [ ] **Step 4: Implement** the derived arm over `DocFacts`: the shrink guard reads `augmentation::get` only when a row exists at the target's path; the frontmatter `id:` that is already in the file is kept (the arm mints none and never seeds one from a row id); the result is `written_names`. The old arm stays byte-identical. Update the three prompt texts to say a body write records a `field_patch` event on a checkout that has not opted in only; state that a derived write records no `field_patch` event and that its only catalog write is the refresh of an existing row at the same path. Remove Task 1's `allow(dead_code)`.
- [ ] **Step 5: Run the tests again** — expected PASS, plus `… cargo test --lib prompts` and `… cargo test --lib tools::artifact`. Commit — `feat(librarian): update on an opted-in checkout edits the file, refreshes an existing row, forks nothing in a worktree and writes no field_patch (E6a Task 2b)`.

### Task 3: `delete` takes a derived arm

**Files:**
- Modify: `src/librarian/tools/delete.rs`, `src/librarian/tools/doc_ref.rs` (`DERIVED_WRITE_ACTIONS` gains `"delete"`)
- Test: `delete.rs`, `write_result_derived_tests.rs`

**Interfaces:**
- Consumes: `resolve_for_write`; `artifact::delete` and `artifact_store.delete(id)` as today, on the row of R6 only.
- Produces: the derived arm per R6.

- [ ] **Step 1: Write the failing tests:** `delete_by_key_removes_the_file_and_names_key_and_rel_path` (no `abs_path`); `delete_removes_the_old_row_and_its_cascade_at_the_same_path`; `delete_with_no_old_row_succeeds`; `delete_in_a_worktree_leaves_the_main_row_its_events_params_and_vectors` (Review Focus 4); `delete_in_a_worktree_removes_a_shadow_row_at_the_worktree_path`; `a_dry_run_reports_the_cascades_that_exist_and_deletes_nothing`; `delete_refuses_a_file_outside_the_managed_roots_and_a_directory`; `a_broken_index_refuses_the_delete_and_keeps_the_file`; `refusals_name_no_absolute_path`; `a_checkout_that_has_not_opted_in_writes_exactly_as_before`.
- [ ] **Step 2: Run them** — `… cargo test --lib delete`. Expected: FAIL.
- [ ] **Step 3: Implement** the arm; keep the managed-roots and catalogued-directory guards (`managed_base`, `refuse_catalogued_dir_outside_repo`) on the target's `abs_path`; the old arm and its `is_main_checkout_artifact` refusal stay.
- [ ] **Step 4: Run the tests again** — expected PASS.
- [ ] **Step 5: Commit** — `feat(librarian): delete on an opted-in checkout removes the file and the old row at its own path, never the main checkout's (E6a Task 3)`.

### Task 4: `write_anchors` and `box end` on the derived index

**Files:**
- Modify: `src/librarian/tools/lifecycle_anchors.rs`, `src/cli/boxes/door.rs` (`set_anchors`), `src/memory/intent/boxes.rs` (`DocDoor::set_anchors`, `created_old_id`), `src/cli/boxes/end.rs` (`catalog_counts`, `answer`, `CATALOG_STEP`, `CATALOG_UNREADABLE`, module doc)
- Test: `lifecycle_anchors.rs` (4 tests), `end.rs` (`:1302,1379,1398,1405`), `door.rs`

**Interfaces:**
- Consumes: `resolve_for_write`, `refresh_old_row_if_present`.
- Produces: `write_anchors(ctx, doc: &str /* key or id */, anchors) -> Result<Value>` whose derived arm resolves with `resolve_for_write`, proves the entry is a `decision` from the file (as today), writes the file and refreshes an existing row (R4); `end_in` on a derived checkout builds counts of moved files whose old id holds typed events only (R8).

- [ ] **Step 1: Write the failing tests:** `write_anchors_by_key_writes_the_file_and_no_new_row`; `write_anchors_refreshes_an_existing_row`; `write_anchors_refuses_an_entry_that_is_not_a_decision`; `write_anchors_in_a_worktree_writes_the_worktrees_file`; `write_anchors_refusals_name_no_absolute_path`; `end_on_a_derived_checkout_reports_no_row_counts_and_lists_the_old_id_only_for_files_with_typed_events` (R8), `doc_graft_from_the_old_id_to_the_new_path_refuses_on_a_derived_checkout`; `end_on_a_derived_checkout_without_typed_events_says_nothing_about_the_catalog`; `end_on_a_checkout_that_has_not_opted_in_is_unchanged` (the four existing `catalog_counts` tests keep passing on the old arm).
- [ ] **Step 2: Run them** — `… cargo test --lib lifecycle_anchors`, `… cli::boxes::end`, `… cli::boxes::door`. Expected: FAIL.
- [ ] **Step 3: Implement** per R4 and R8. `DocDoor::set_anchors` passes the entry's key (the create result names it) on a derived checkout; `created_old_id` stays for the old arm.
- [ ] **Step 4: Run the tests again** — expected PASS.
- [ ] **Step 5: Commit** — `feat(librarian): write_anchors and box end on an opted-in checkout use the derived index (E6a Task 4)`.

### Task 5: Box writes from a linked worktree

**Files:**
- Modify: `src/memory/intent/boxes.rs` (`linked_worktree` doc comments, `DocDoor::root` doc, `created_old_id`), `src/cli/boxes/{write.rs,promote.rs,end.rs}`, `src/tools/memory/intent.rs` (`refuse_box_write_in_a_worktree`, `box_root`)
- Test: `write.rs` (`:2203,3174,3589,4431`), `promote.rs:972`, `end.rs:894`, `tools/memory/tests/intent.rs` (`worktree_fixture`, `:1416`, `:1514`); unchanged: `run_verb.rs:1159`, `pending.rs:433`, `read.rs:3548`, the `tests/cli_box.rs` flush and sweep tests

**Interfaces:**
- Consumes: `derived_writes_open`, the batched-commit flag (`schema.commit == CommitMode::Batched`, and `load_collection` on the MCP route).
- Produces: the lift per R7: at each CLI site and on the MCP route, `linked_worktree(root)` refuses only when the gate is closed or the box is batched; `box_root` maps to the session root when the gate is open.

- [ ] **Step 1: Write the failing tests:** `now_in_a_linked_worktree_writes_the_worktree_entry_and_lists_it` (CLI and MCP route, one each); `add_in_a_linked_worktree_lands_in_the_worktree_and_a_list_there_shows_it`; `an_unbatched_add_in_a_worktree_commits_on_the_worktrees_branch`; `a_batched_box_in_a_linked_worktree_is_still_refused` (both routes); `a_linked_worktree_on_a_checkout_that_has_not_opted_in_is_still_refused_naming_the_main_checkout` (the four CLI refusal tests keep passing on that path); `a_broken_index_refuses_a_box_write_in_a_worktree`; `close_supersede_reaffirm_promote_and_end_in_a_linked_worktree_write_the_worktree_files`; `box_reads_in_a_linked_worktree_see_the_worktrees_folder`. Rewrite the module and doc comments that say a box write never runs in a linked worktree.
- [ ] **Step 2: Run them** — `… cargo test --lib cli::boxes`, `… tools::memory`. Expected: FAIL.
- [ ] **Step 3: Implement** R7. The facts it rests on are stated under Measured seams; if reading `commit.rs` and `record.rs` shows an unbatched write that leaves a record outside the checkout, stop and report instead of guessing.
- [ ] **Step 4: Run the tests again** — expected PASS; also `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --test cli_box` for the flush and sweep tests.
- [ ] **Step 5: Commit** — `feat(boxes): box writes from a linked worktree on an opted-in checkout resolve in the worktree; batched boxes keep the refusal (E6a Task 5)`.

### Task 6: Guide text, measurement, gate (E6a)

**Files:**
- Modify: `src/prompts/guides/librarian-runtime.md` and `src/prompts/guides/librarian.md` (what a write on an opted-in checkout does and does not touch, the rollback switch, the one catalog write); `docs/manual/src/concepts/artifact-cli.md` if it states the old behaviour
- Create: `docs/research/data/2026-11-2x-e6a-derived-writes.txt` (run date in the name)

- [ ] **Step 1:** State in one or two sentences per guide: on an opted-in checkout `update`, `delete` and box writes resolve keys over the derived index, edit files in the session's own checkout (also in a linked worktree, not for batched boxes), keep an existing old row in step (their only catalog write) and record no `field_patch` event; `CODESCOUT_DERIVED_WRITES=0`, read at server start, sends them back to the old arm; `create`, typed events, params and link rows still use the old catalog. Run `… cargo test --lib prompts`.
- [ ] **Step 2: Measure.** On a scratch opted-in checkout under `/dev/shm`: p50/p90 of 10 runs of `update` by key, old arm against derived arm (the derived arm opens the index per call: `read_fresh` may refresh), the old-catalog row count before and after an update and a delete (must not grow on the derived arm), and one box `now` from a worktree. Record method, commands, numbers and blind spots (`docs/PROBES.md`); never claim more than the numbers show.
- [ ] **Step 3: Commit** guide and data file.
- [ ] **Step 4: Gate** — `TMPDIR=/dev/shm ./scripts/gate.sh` in the background, plus the server-stack clippy by hand. Then the E6a whole-branch review and one fix wave, as in E5c.

## E6b — the typed actions, doctor and the indexer (re-measured after E6a)

Each task keeps the shape of the E6a tasks (failing tests first, derived arm gated by `derived_writes_open`, old arm byte-identical, a `…writes_exactly_as_before` test, a `refusals_name_no_absolute_path` test). The first step of the first E6b dispatch is a fresh seam scout of the tree E6a leaves. `name_the_target` (`artifact.rs:243-255`) needs a derived branch once the typed verbs join `DERIVED_WRITE_ACTIONS`.

### Task 7: `ensure_old_row`, and `create` takes a derived arm

**Files:** `src/librarian/tools/old_row.rs`, `src/librarian/tools/create.rs` (`write_new`, `finalize_in_tx`), `tests`.
**Interfaces:** produces `ensure_old_row(ctx, &WriteTarget) -> anyhow::Result<String>` per R4 (insert only; the session's id and `abs_path` pair; `ensure_registration` in a worktree); the derived arm of `create`: `normalize_rel_path`, `validate_rel_path`, the symlink and outside-repo refusals, the frontmatter render, `protected_files::check_write`, `write_new_utf8` (`create_new`; `AlreadyExists` is the race refusal the row used to settle), key check against the files for entry creates, the declared-prefix refusal read from each document's frontmatter on disk (the index has no prefix column and the schema may not change), `guard_temp_workspace_write` kept only when `augment` is set, the augmentation stored through `ensure_old_row` only when `art.augment` is set. Tests pin: the main row byte-identical after a worktree ensure; `ensure_old_row` is idempotent; the `id:` written into a derived create's frontmatter in a worktree is stated and matches what doctor's `frontmatter_id_*` checks compare; two creates on one path leave one file.

### Task 8: `append_entry` allocates from the file under one lock (R9)

**Files:** `src/librarian/tools/append_entry.rs`, `src/librarian/catalog/augmentation.rs` (the old allocators stay for the old arm), `src/librarian/catalog/dual_write.rs`, `src/cli/write_lock.rs`, `src/agent/write_guard.rs`.
**Interfaces:** produces `file_allocator::allocate(text, prefix) -> Allocation{ n, body_max, frontmatter_max }` (no `reserved_max` on the derived arm) and one ledger-lock helper both routes take after the project lock. Tests to pin (names from the E6b scout): the three-input response minus `reserved_max`; `allocate_entry_id_never_reissues_an_id_the_archive_still_defines` re-run against the file allocator (the mark is the only memory); index rows count as claimed ids; the refusals before any write (undeclared or uncitable prefix, missing anchor, partial section trio, malformed `**Valid:**`, unresolvable cite); refusals name no absolute path; adoption re-specified by the file alone (`a_retry_after_a_lost_response_adopts_the_section_it_finds`); two `append_entry` calls from the MCP and the CLI on one ledger never share an id and never deadlock (a two-process test, lock order project then ledger); the worktree rule expressed on paths (`refuse_allocation_off_the_main_ledger` for a derived checkout: allocate in the session's checkout, a worktree ledger carries its own mark and git reports a conflict). The flat trackers are not migrated first (D5).

### Task 9: `event_create` on the derived index (R10)

`event_create` resolves its `id`, `also_mutates[]` and a `superseded_by` target through `resolve_for_write`; names twin targets from the index (`twin_mutates_forms` reads old rows today); creates the old row through `ensure_old_row` for the row it keeps; the twin rules and every refusal stay. Tests: the spec-drift `verdict` on an unflagged spec still records the row and answers `text_twin: "skipped: not a single-writer document"`; a note on a `single_writer: true` document writes the twin.

### Task 10: `link`, `augment`, `update_entry` (R12)

`link`: both key fields through `resolve_for_write`; the relation line and the `status: superseded` write stay file edits in the session's checkout; the `links` row and the `superseded_by` event row go through `ensure_old_row`; `grammar_form_of` naming reads the index. `augment` and `update_entry`: resolve through `resolve_for_write`, `ensure_old_row` for the params row, sidecar write-through unchanged. Tests per action: no old row for a document that never needs one; the typed store is written when it is needed.

### Task 11: Doctor checks on a derived checkout (R12)

The catalog-only identity checks listed in R12 report `not_run` with the reason on a derived checkout whose rows are no longer maintained; `summary.not_run` names them; the population scans keep their derived path. Test: the doctor output of an opted-in checkout lists the checks as not run and invents no row-based problem; a checkout that has not opted in is unchanged.

### Task 12: Row writes of `create` and the old indexer stop together (R11)

`create`'s old row and `reindex` / `librarian/mod.rs:844` skip the old phase for a checkout only when every member of every umbrella containing it is opted in (`scope::derived_members` over each umbrella). Tests: a mixed umbrella keeps indexing and keeps writing rows for its opted-in member; a fully opted-in umbrella and a solo opted-in checkout stop; `status` and `find` at umbrella scope answer from derived in the stopped case; `move`, `rekey_prefix`, `gather` and `graft` on a document with no row refuse naming the plain reason (R14). Residual E5c items (status sees only the session checkout, umbrella all-or-nothing) are decided here or re-filed.

### Task 13: Skills (D10), guides, TAXONOMY

Update `reconnaissance`, `tracker-hygiene` and `spec-drift` in `claude-plugins` (`codescout-companion/skills/`) in the same release: the lines the E6b scout lists (`SKILL.md` and `references/` of reconnaissance, `:18-62,103,112-126,413-428` of tracker-hygiene, `:68-71` of spec-drift and `spec-drift.test.sh:24`), the `docs/TAXONOMY.md` recipes and the recipe-check tests in `append_entry.rs`.

### Task 14: Measurement, gate (E6b)

Measure append and event latency on a scratch opted-in checkout. Gate, whole-branch review, one fix wave. Push only on the operator's word.

## Left to the implementer

- Exact refusal wording of `resolve_for_write` (house style of the neighbouring read refusals, no `reindex`).
- Whether `WriteTarget` carries the full `DocumentRow` or a trimmed copy.
- File layout of `old_row.rs` and `write_target.rs` if a file grows past what one reader can hold.

## Self-review notes

- Spec coverage: D3 (opt-in only) is the Global Constraints' first line and every `…writes_exactly_as_before` test; D4 is R5 and Task 2; D5 is R9 and Task 8; D6 (revised) is R10 and Task 9; D7 is the two-slice structure (the review moved `create` into E6b so that E6a is releasable alone); D8 is not touched (E7); D10 is Task 13.
- Types: `WriteTarget`, `WriteResolution`, `resolve_for_write`, `derived_writes_open`, `refresh_old_row_if_present`, `ensure_old_row` and `DERIVED_WRITE_ACTIONS` are defined once (Tasks 1, 2, 7) and used with those names.
- Review of 2026-11-23 (Opus): all Critical and Important findings are applied: `create` stays on rows through E6a (R4); worktree `delete` cannot touch the main row (R6); `ensure_old_row` is insert-only with the session's id and path (R4); `update` handles catalog-only fields without silent no-ops (R13); rows are refreshed, not left stale (R4); an old-catalog-only hex id goes to the old arm (R2); refusals reuse `rel_path` (Global Constraints); the ledger lock has its own file and a fixed order (R9); a rollback switch and a broken-index rule exist (R1); the box rule states its facts (R7); the foreign-key question is answered from the code (Measured seams).
- Honest limits: E6b tasks are outlines, not code-level tasks, because E6a changes the contracts they build on; the plan says so and gates on a fresh scout. A derived write's only catalog write is the refresh of an existing row (it fires the audit trigger). During E6a, old-arm typed verbs still fork in a worktree while `update` does not, so two worktree models coexist until E6b.
