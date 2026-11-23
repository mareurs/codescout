---
id: af5196ac4c191ac3
kind: plan
status: draft
title: 'Artifact identity Plan E6: writes on the derived index (E6a door, boxes and anchors; E6b typed actions, doctor, indexer)'
---

# Artifact identity Plan E6: writes on the derived index (E6a door and boxes, E6b typed actions) — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On opted-in checkouts, the document writes stop depending on old-catalog rows: E6a moves `doc` `create`, `update`, `delete`, the box lifecycle writes (including from a linked worktree) and `write_anchors` onto the derived index and the files; E6b moves `append_entry`, `event_create`, `link`, `augment`, `update_entry`, the catalog-only doctor checks and the old indexer. Checkouts that have not opted in keep today's behaviour byte for byte.

**Architecture:** The write path gets two arms, as the read path has. The derived arm is taken exactly when `derived_checkout(ctx)` is `Some`. It resolves a key or an id to a `WriteTarget` over the derived index (`resolve_for_write`), edits the file in the session's own checkout, and writes no old-catalog row. The old catalog stays a lazily filled side store for the typed state that has no file home (events, params, link rows): `ensure_old_row` creates a minimal row for a document at the moment one of those stores needs it.

**Tech Stack:** Rust, rusqlite, git2, tokio.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`. Decisions D1 to D10 of `docs/research/2026-11-22-artifact-identity-e6-e8-remeasure.md` (id `22da747e854dd556`), with the operator's rulings of 2026-11-23: D6 revised (R10), D5 confirmed with one shared lock (R9), linked worktrees resolve in the session's own checkout (R3). Previous plan: `docs/superpowers/plans/2026-11-22-artifact-identity-plan-e5c-umbrella-status.md` (id `06e3ac12451907c8`). Seam measurements: `docs/research/data/2026-11-23-e6-seams-e6a.md` and `...-e6b.md` (the two scout reports of 2026-11-23, tree `47cbdba84`). Residuals that touch this code: local box `identity-e5-e8`.

**Base:** `integration/identity-e4-e8-20261117` at `47cbdba84` (E1–E5c, gate green).

**Gating:** E6a is built and gated first (Tasks 1 to 7). **E6b (Tasks 8 to 13) is outlined here and re-measured against the tree E6a leaves, before its first dispatch**: its resolver, `ensure_old_row` and worktree rules are E6a's products, and the plan states the contract it expects, not the code.

## Global Constraints

- Opt-in only: the derived arm runs only when `derived_checkout(ctx)` is `Some` (committed root `.gitignore` line `/.codescout/derived.db*`). A checkout that has not opted in, or a context that does not read derived, gets results and old-catalog rows byte-identical to the base.
- The derived arm never reads or writes an old-catalog row for key resolution, path, kind or status. The only old-catalog access it may make is through `ensure_old_row` (typed state) and the delete cascade (R6).
- Refusals of the derived arm never name `reindex` and never name an absolute path (E4a-R10). Output on the derived path names a document by `key` and `rel_path`, never `abs_path`.
- No catalog lock is held across a derived read (`read_fresh`), a file write or a git call (E4a-R20).
- No change to `derived.db`'s schema (`SCHEMA_VERSION` 3) or to the vectors sidecar (`FORMAT_VERSION` 1).
- No new tool parameter (`TOOL_SURFACE_CHAR_BUDGET = 57_574`, `src/server.rs`). New output fields are allowed.
- Every new constant whose name holds CAP, LIMIT, MAX, BUDGET or THRESHOLD carries its `// cap-class:` line. A `#[cfg(test)] mod` sits below every production item of its file. Expected failures are `RecoverableError` (`get_guide("error-handling")`).
- Agent-facing text states the current situation only, with no history words (`src/prompts/README.md`). Bump `ONBOARDING_VERSION` when an onboarding surface changes.
- Targeted tests per commit: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib <filter>`, and **every repo-wide guard test of a file you touch** (E5c lesson: a filtered run missed `every_embed_call_outside_the_seam_is_the_dimension_probe`). The full gate once at integration; `cargo clippy --workspace --all-targets --features server-stack -- -D warnings` by hand when a Qdrant file changed. Never `git add -f`; the SDD workspace is git-ignored scratch.
- Commit by pathspec after `git add` and a read of `git diff --cached`; never `--no-verify`.

## Measured seams (2026-11-23, tree `47cbdba84`)

- **Door:** `Artifact::call` (`src/librarian/tools/artifact.rs:623`) runs `doc_ref::resolve_doc_refs` (`doc_ref.rs:87`), which turns a key into a 16-hex old id. It skips the old resolver only for `DERIVED_READ_ACTIONS = ["get","event_list","graph","state_at"]` on a derived checkout (`doc_ref.rs:47`). Every write action goes through `document_id_of(.., KeyUse::Write)` (`cite_text.rs:188,249`), which reads old rows.
- **The verbs re-read the old row by id:** `update.rs:585`, `delete.rs:68`, `lifecycle_anchors.rs:40` call `artifact::get` for `abs_path`, `kind`, `status`, `title`, `owners`, `tags`. A hex id skips resolution and meets the same call. So a resolver alone does not free the verbs.
- **`create` resolves no key.** It builds the old row itself (`create.rs:590 write_new`, `upsert_and_mint_slug`, `finalize_in_tx`: augmentation params and `worktree::ensure_registration`), plus `refuse_taken_prefixes` (reads old augmentation params) and `guard_temp_workspace_write` (reads the old catalog's paths). Entry creates (`create_lifecycle::entry_mode`) read files only before `write_new`.
- **`update`** (`update.rs:539`): `worktree::resolve_write_target` (`worktree.rs:239`) forks a shadow row, a `worktree_fork` event and a `worktree_of` link into the old catalog in a worktree session; then the row upsert (~`:976`), `augmentation::merge_params`, and the only `field_patch` writer on a body change (`:985-1007`, swallowed `let _`). **`delete`** refuses a main row from a worktree (`delete.rs:78`) and cascades through the old row (`artifact::delete`, then `artifact_store.delete(old id)`).
- **Derived read side to build on:** `derived_checkout` (`tools/mod.rs:179`), `read_fresh` (`get_derived.rs:302`), `resolve_for_read` (`doc_ref.rs:377`, returns `ReadResolution::{Checkout(ReadTarget{rel_path,old_id,hex_input}), OldCatalog{id}}`), `old_id_for` (`doc_ref.rs:545`), `query::{document_at, documents_with_key, is_skipped, skipped_with_key, DocumentRow{rel_path,key,kind,status,title,owners,tags,topic,time_scope,..}}`, `written_names`. A write is visible to the index lazily, on the next `open_fresh` (`layer_matches` re-reads changed files); no write-time hook exists.
- **Box refusal** (`linked_worktree`, `src/memory/intent/boxes.rs:86`): CLI sites `write.rs` (add `:482`, rewrite `:1130`, supersede `:1356`, reaffirm `:1435`), `promote.rs:179`, `end.rs:236`, `run_verb.rs:374` (batched boxes only), `flush.rs:775`, `pending.rs:239` (sweep), `read.rs:1230` (a READ, `--meaning`); MCP route `tools/memory/intent.rs` `refuse_box_write_in_a_worktree` (`:453`) and `box_root` (`:349`, maps a worktree root to main for reads and writes). The CLI door already uses the session root (`door.rs`), and `create` already lands in the worktree.
- `write_anchors` (`lifecycle_anchors.rs:39`, one caller `cli/boxes/door.rs:76 set_anchors`) reads the old row and upserts it. `end.rs:466 catalog_counts` (one caller `end_in`) counts old rows and events of moved files because old ids hash the absolute path. `has_kind("superseded_by")` is called only from the old arms of `get`, `state_at`, `workspace_state_at`, never from a write.
- E6b facts: no per-ledger file lock exists (the project flock `.codescout/write.lock` plus a machine-wide SQLite `IMMEDIATE` transaction serialise appends; MCP and CLI may lock different lock files, `cli/write_lock.rs:11-14`); `entry_reservation` is read only by the prose allocator (`augmentation.rs:1951`) and touched by graft, rekey, gc, mv as table maintenance; `event_create` keeps the row and writes a text twin only for a `single_writer: true` document (`event_text::twin_home_refusal`), and no document under `docs/` carries the flag; `link` already writes its relation line into the source file; `augment` shape already has the committed sidecar `docs/augmentations/`, only `params` is catalog-only; `event_list` and `get` already read events from the file's `## Events` sections on a derived checkout, while `state_at`, `graph` and the freshness readers still read old rows.

## Rulings

- **R1 — Two arms, one gate.** Each write verb gets a derived arm taken iff `derived_checkout(ctx)?` is `Some`; the old arm is untouched. The derived arm's refusals are its own and name no `reindex`.
- **R2 — The door skips the old resolver for the actions whose verb has a derived arm.** `DERIVED_WRITE_ACTIONS` (new, `doc_ref.rs`) lists them (Task 2 adds `update`, Task 3 `delete`; E6b adds the rest); on a derived checkout `resolve_doc_refs` leaves their key fields as typed, and the verb's derived arm calls `resolve_for_write` with the original text (a key, `[[repo/key]]` or a hex id, as `resolve_for_read` accepts).
- **R3 — A linked worktree resolves in its own checkout and forks nothing.** `WriteTarget.abs_path = project.git_root.join(rel_path)` (the session's checkout; `CurrentProject.git_root` is the worktree's own root), and the derived arm skips `worktree::resolve_write_target`: no shadow row, no `worktree_fork` event, no `worktree_of` link. Git tracks the branch relationship. `delete` from a worktree deletes the worktree's file. Cost if wrong: the old fork bookkeeping (merge_worktree) has nothing to merge for opted-in checkouts; the file is the merge unit.
- **R4 — The old catalog is a lazily filled side store.** `ensure_old_row(ctx, &WriteTarget) -> Result<String /* old id */>` upserts a minimal old row (id `artifact_id_from_abs(<session or main root>/<rel>)` as `old_id_for` computes it; kind, status, title, owners, tags from the index row; `abs_path` from the target; file hash from disk) only when a typed store needs the foreign key: `create` with `augment` (Task 4), and in E6b `event_create`, `augment`, `update_entry`, the `links` row of `link`. Whether those stores enforce the foreign key is verified in Task 4 Step 1, not assumed. Document verbs themselves never call it.
- **R5 — `field_patch`.** The derived arm of `update` writes no `field_patch` event on a body change (D4). The old arm keeps writing it. A caller-written `field_patch` typed event (`event_create`) stays. The default `parent_event_id` of the next event, `get`'s old arm and delete's dry-run `has_events` change only on derived checkouts, which read events from files.
- **R6 — `delete` on a derived checkout** removes the file, then removes the old row if one exists (the existing cascade: events, links, params), then the old-id vectors, and answers `{key, rel_path, deleted, vectors_deleted}` without `abs_path`. A dry run reports what exists, including the old row's cascades when a row exists.
- **R7 — Box writes in a worktree.** On a derived checkout the refusal is lifted for unbatched boxes at the CLI sites (`add`, `now`/`edit`/`close`, `supersede`, `reaffirm`, `promote`, `end`) and on the MCP route (`refuse_box_write_in_a_worktree` and the main-mapping in `box_root`). A **batched** box keeps the refusal (its pending records live in the checkout's `.codescout/state/batched/` and only the main checkout flushes), as do `flush`, the `pending` sweep, the batched `run_verb` and the `--meaning` read. Cost if wrong: a batched box needs a later slice.
- **R8 — `box end` on a derived checkout** drops the old-row count and the reindex step. It keeps one count: moved files whose old id (the hash of the old path) holds typed events, and names `doc(graft, from_id, into_id)` for those, because typed events stay keyed by the old path hash until events have a file home. Cost if wrong: an `end` that moves a file with events leaves the events under the old path id.
- **R9 — Allocator (E6b, operator-confirmed).** `append_entry` on a derived checkout allocates `max(frontmatter mark, body max incl. index rows) + 1` per prefix under one per-checkout lock file (`.codescout/write.lock` at the checkout's git root) that the MCP and the CLI both take; `entry_reservation` is not read or written there. Orphan adoption is re-specified by the file alone (Task 8).
- **R10 — Events (E6b, operator-revised D6).** `event_create` on a derived checkout keeps today's behaviour: it records the row and writes the text twin only for a `single_writer: true` document. It refuses nothing new. The row needs `ensure_old_row` (R4).
- **R11 — E6b stops the old indexer per checkout only while the whole umbrella reads derived.** A mixed umbrella's semantic and structured calls answer from the old catalog (E4b2-R9), so an opted-in member must stay indexed there until every member of its umbrellas has opted in. Cost if wrong: an old-path umbrella answer misses an opted-in member.
- **R12 — `link`, `augment`, `update_entry` (E6b).** `link` keeps its file line (already the home) and writes the `links` row through `ensure_old_row`; `augment` shape keeps its sidecar and `params` stay in the old catalog; `update_entry` keeps the params row. The catalog-only doctor identity checks (`frontmatter_id_*`, `row_behind_file`, `missing_file`, `abs_path_*`, `worktree_scoped_row`) report `not_run` on a derived checkout, whose index cannot be behind its files.

## Review Focus

1. A write by key to a document that has no old row (an opted-in checkout the old indexer never saw) → the file changes, no old row appears, and the result names `key` and `rel_path` (Task 2 test `update_by_key_edits_the_file_and_writes_no_old_row`).
2. Two documents share a key, or the file is on disk but git-ignored or outside the key space → the write is refused naming the holders' paths or the reason, the file is untouched, the refusal names no `reindex` and no absolute path (Task 1 tests `a_shared_key_is_refused_naming_each_holder`, `a_file_on_disk_the_index_does_not_hold_is_refused`).
3. A linked-worktree session updates a document → the worktree's file changes, the main checkout's file does not, and no shadow row, `worktree_fork` event or `worktree_of` link is written (Task 2 test `update_in_a_worktree_session_edits_the_worktree_file_and_forks_nothing`).
4. A checkout that has not opted in → `create`, `update` and `delete` return the base output and leave the base rows (Tasks 2 to 4 tests `a_checkout_that_has_not_opted_in_writes_exactly_as_before`).
5. A box `now` from a linked worktree on an unbatched box writes the entry file in the worktree and `list` from the worktree shows it; a batched box in the same worktree is still refused (Task 6 tests `now_in_a_linked_worktree_writes_the_worktree_entry_and_lists_it`, `a_batched_box_in_a_linked_worktree_is_still_refused`).

---

## E6a — the door, the boxes and the anchors

### Task 1: The write-key resolver

**Files:**
- Create: `src/librarian/tools/write_target.rs`
- Modify: `src/librarian/tools/mod.rs` (module line)
- Test: `write_target.rs` test module (fixtures `testfixture::{derived_ctx, repo_with_worktree}`, `derived::testkit::{committed_checkout, opted_in, linked_worktree}`)

**Interfaces:**
- Consumes: `derived_checkout`, `read_fresh`, `resolve_for_read`, `query::{document_at, is_skipped}`, `old_id_for`.
- Produces: `pub(crate) struct WriteTarget { pub rel_path: String, pub abs_path: PathBuf, pub key: String, pub row: query::DocumentRow, pub old_id: String }` and `pub(crate) async fn resolve_for_write(ctx: &ToolContext, project: &CurrentProject, field: &str, text: &str) -> anyhow::Result<WriteTarget>`.

- [ ] **Step 1: Write the failing tests:** `a_key_resolves_to_its_checkout_path`; `a_hex_id_resolves_to_the_same_target`; `a_shared_key_is_refused_naming_each_holder`; `a_deleted_working_tree_file_is_refused`; `a_file_on_disk_the_index_does_not_hold_is_refused` (git-ignored file, and a symlink); `a_key_outside_the_key_space_is_refused_with_the_reason`; `refusals_name_neither_reindex_nor_an_absolute_path`; `a_worktree_session_gets_the_worktrees_own_path` (R3: `abs_path` under the worktree root, not main); `a_checkout_that_has_not_opted_in_is_not_this_resolvers_business` (the caller gates on `derived_checkout`; the test pins that `resolve_for_write` is never reached from the old arm).
- [ ] **Step 2: Run them** — `… cargo test --lib write_target`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** `resolve_for_write` as `read_fresh` + `resolve_for_read`, then turn every `OldCatalog` arm and every skipped file into a refusal, refuse a `deleted` layer row and a file that is not a regular file on disk (`symlink_metadata`), and build `abs_path` from `project.git_root`. One helper returns the `DocumentRow` so the verbs need no `artifact::get`.
- [ ] **Step 4: Run the tests again** — expected PASS.
- [ ] **Step 5: Commit** — `feat(librarian): a write-key resolver over the derived index (E6a Task 1)`.

### Task 2: `update` takes a derived arm

**Files:**
- Modify: `src/librarian/tools/doc_ref.rs` (`DERIVED_WRITE_ACTIONS`, `resolve_doc_refs`)
- Modify: `src/librarian/tools/update.rs`
- Modify: `src/prompts/guides/librarian.md` and `src/librarian/tools/artifact.rs:509` (the `field_patch` sentence, R5), `src/prompts/guides/iron-laws-detail.md:268`
- Test: `update.rs`, `write_result_derived_tests.rs`, `doc_ref.rs`

**Interfaces:**
- Consumes: `resolve_for_write` (Task 1).
- Produces: `doc_ref::DERIVED_WRITE_ACTIONS: [&str; 1] = ["update"]` (Tasks 3 and E6b extend it); in `update.rs` a derived arm that edits the file, takes `kind`, `status`, `title`, `owners`, `tags` from `WriteTarget.row`, never calls `worktree::resolve_write_target`, `artifact::get`, `artifact::upsert_and_mint_slug`, `augmentation::merge_params` or `events::insert`.

- [ ] **Step 1: Write the failing tests:** `update_by_key_edits_the_file_and_writes_no_old_row` (Review Focus 1: assert the old catalog's `artifact` table is unchanged); `update_in_a_worktree_session_edits_the_worktree_file_and_forks_nothing` (Review Focus 3: main file byte-equal, no `worktree_fork` event, no `worktree_of` link, no shadow row); `a_body_update_writes_no_field_patch_event_on_a_derived_checkout`; `a_derived_update_that_refuses_leaves_the_file_unchanged`; `a_checkout_that_has_not_opted_in_writes_exactly_as_before` (base output and rows). Rewrite `body_patch_event_emitted_on_body_change` (`update.rs:4268`) to run on a non-opted-in context, keeping it as the old arm's pin. `a_write_by_key_on_an_opted_in_checkout_reaches_the_verb_unresolved` in `doc_ref.rs`; the existing `a_write_by_a_derived_unique_key_is_refused_while_its_old_rows_are_two_none_or_gone` (~`doc_ref.rs:2167`) must be re-read: it pins the old resolver and stays on the old arm.
- [ ] **Step 2: Run them** — `… cargo test --lib update`, `… doc_ref`, `… write_result_derived`. Expected: FAIL.
- [ ] **Step 3: Implement** the derived arm: reuse the file-edit body of `update::call` (lifecycle entry updates, shrink guard reading `augmentation::get` by `old_id` only if a row exists, frontmatter seed from `WriteTarget.row`, `write_catalogued_file`), and the result of `written_names`. Keep the old arm byte-identical. Update the three prompt texts to say a body write records a `field_patch` event on a checkout that has not opted in only.
- [ ] **Step 4: Run the tests again** — expected PASS, plus `… cargo test --lib prompts` and `… cargo test --lib tools::artifact`.
- [ ] **Step 5: Commit** — `feat(librarian): update on an opted-in checkout edits the file without an old row, in a worktree without a fork, without a field_patch event (E6a Task 2)`.

### Task 3: `delete` takes a derived arm

**Files:**
- Modify: `src/librarian/tools/delete.rs`, `src/librarian/tools/doc_ref.rs` (`DERIVED_WRITE_ACTIONS` gains `"delete"`)
- Test: `delete.rs`, `write_result_derived_tests.rs`

**Interfaces:**
- Consumes: `resolve_for_write`; `artifact::delete` and `artifact_store.delete(old_id)` as today.
- Produces: the derived arm per R6.

- [ ] **Step 1: Write the failing tests:** `delete_by_key_removes_the_file_and_names_key_and_rel_path` (no `abs_path` in the output); `delete_removes_the_old_row_and_its_cascade_when_one_exists`; `delete_with_no_old_row_succeeds`; `a_dry_run_reports_the_cascades_that_exist_and_deletes_nothing`; `delete_in_a_worktree_session_deletes_the_worktrees_file` (R3); `delete_refuses_a_file_outside_the_managed_roots_and_a_directory`; `a_checkout_that_has_not_opted_in_writes_exactly_as_before`.
- [ ] **Step 2: Run them** — `… cargo test --lib delete`. Expected: FAIL.
- [ ] **Step 3: Implement** the arm; keep the managed-roots and catalogued-directory guards (`managed_base`, `refuse_catalogued_dir_outside_repo`) on the target's `abs_path`; the old arm and its `is_main_checkout_artifact` refusal stay as they are.
- [ ] **Step 4: Run the tests again** — expected PASS.
- [ ] **Step 5: Commit** — `feat(librarian): delete on an opted-in checkout removes the file and any old row by key (E6a Task 3)`.

### Task 4: `ensure_old_row`, and `create` takes a derived arm

**Files:**
- Create: `src/librarian/tools/old_row.rs` (`ensure_old_row`)
- Modify: `src/librarian/tools/create.rs` (`write_new`, `finalize_in_tx`), `src/librarian/tools/mod.rs`
- Test: `old_row.rs`, `create.rs`, `create_lifecycle_tests.rs`, `write_result_derived_tests.rs`

**Interfaces:**
- Consumes: `WriteTarget` (Task 1); the old catalog's `artifact::upsert_and_mint_slug`.
- Produces: `pub(crate) fn ensure_old_row(ctx: &ToolContext, target: &WriteTarget) -> anyhow::Result<String>` (R4; idempotent; no catalog lock held across a file read); the derived arm of `create`.

- [ ] **Step 1: Verify, then write the failing tests.** Read the `events`, `links`, `augmentation` DDL (`catalog/schema.sql`) and say in the report whether a foreign key onto `artifact(id)` is enforced (`PRAGMA foreign_keys`); this decides whether `ensure_old_row` is needed by event/link/params writes. Tests: `ensure_old_row_creates_a_minimal_row_once` (idempotent, fields from the index row, file hash from disk); `create_writes_the_file_and_no_old_row` (plain create, opted-in); `create_with_augment_ensures_the_row_and_stores_the_params`; `a_create_that_finds_the_path_taken_refuses_and_writes_nothing` (the race the row used to settle: two creates on one path, the second sees `AlreadyExists`); `an_entry_create_checks_its_key_against_the_files_and_writes_no_old_row`; `create_in_a_worktree_session_lands_in_the_worktree_and_registers_nothing`; `a_create_claiming_a_declared_entry_prefix_is_refused` (the derived source of declared prefixes is the one doctor's `entry_prefix_declared_twice` scan reads; if the index exposes none, add one query in `derived/query.rs` and test it); `a_checkout_that_has_not_opted_in_writes_exactly_as_before`.
- [ ] **Step 2: Run them** — `… cargo test --lib old_row`, `… create`. Expected: FAIL.
- [ ] **Step 3: Implement.** The derived arm keeps `normalize_rel_path`, `validate_rel_path`, the symlink and outside-repo refusals, the frontmatter render and `protected_files::check_write`; publishes with `write_new_utf8` (`create_new`); skips `upsert_and_mint_slug`, `ensure_registration` and the row-based `refuse_taken_prefixes`; writes the augmentation through `ensure_old_row` only when `art.augment` is set. Decide in the report whether `guard_temp_workspace_write` (reads the old catalog's paths) is kept as is; keep it unless it needs a row.
- [ ] **Step 4: Run the tests again** — expected PASS.
- [ ] **Step 5: Commit** — `feat(librarian): create on an opted-in checkout writes the file and no old row; ensure_old_row for typed state (E6a Task 4)`.

### Task 5: `write_anchors` and `box end` on the derived index

**Files:**
- Modify: `src/librarian/tools/lifecycle_anchors.rs`, `src/cli/boxes/door.rs` (`set_anchors`), `src/memory/intent/boxes.rs` (`DocDoor::set_anchors`, `created_old_id`), `src/cli/boxes/end.rs` (`catalog_counts`, `answer`, `CATALOG_STEP`, `CATALOG_UNREADABLE`, module doc)
- Test: `lifecycle_anchors.rs` (4 tests), `end.rs` (`:1302,1379,1398,1405`), `door.rs`

**Interfaces:**
- Consumes: `resolve_for_write`.
- Produces: `write_anchors(ctx, doc: &str /* key or id */, anchors) -> Result<Value>` whose derived arm resolves with `resolve_for_write`, proves the entry is a `decision` from the file (as today), writes the file and **no row**; `end_in` on a derived checkout builds counts of moved files whose old id holds typed events only (R8).

- [ ] **Step 1: Write the failing tests:** `write_anchors_by_key_writes_the_file_and_no_old_row`; `write_anchors_refuses_an_entry_that_is_not_a_decision`; `write_anchors_in_a_worktree_writes_the_worktrees_file`; `end_on_a_derived_checkout_reports_no_row_counts_and_names_graft_only_for_files_with_typed_events` (R8); `end_on_a_derived_checkout_without_typed_events_says_nothing_about_the_catalog`; `end_on_a_checkout_that_has_not_opted_in_is_unchanged` (the four existing `catalog_counts` tests keep passing on the old arm).
- [ ] **Step 2: Run them** — `… cargo test --lib lifecycle_anchors`, `… cli::boxes::end`, `… cli::boxes::door`. Expected: FAIL.
- [ ] **Step 3: Implement** per R8. `DocDoor::set_anchors` passes the entry's key (the create result names it) instead of an old id on a derived checkout; `created_old_id` stays for the old arm.
- [ ] **Step 4: Run the tests again** — expected PASS.
- [ ] **Step 5: Commit** — `feat(librarian): write_anchors and box end on an opted-in checkout use the derived index (E6a Task 5)`.

### Task 6: Box writes from a linked worktree

**Files:**
- Modify: `src/memory/intent/boxes.rs` (`linked_worktree` doc comments, `DocDoor::root` doc, `created_old_id`), `src/cli/boxes/{write.rs,promote.rs,end.rs}`, `src/tools/memory/intent.rs` (`refuse_box_write_in_a_worktree`, `box_root`)
- Test: `write.rs` (`:2203,3174,3589,4431`), `promote.rs:972`, `end.rs:894`, `tools/memory/tests/intent.rs` (`worktree_fixture`, `:1416`, `:1514`); unchanged: `run_verb.rs:1159`, `pending.rs:433`, `read.rs:3548`, `tests/cli_box.rs` flush and sweep tests

**Interfaces:**
- Consumes: `derived_checkout` (the refusal is lifted only when it is `Some`), the batched-commit flag `schema.commit == CommitMode::Batched`.
- Produces: the lift per R7: at each CLI site and the MCP route, `linked_worktree(root)` refuses only when the checkout has not opted in or the box is batched; `box_root` maps to the session root on a derived checkout.

- [ ] **Step 1: Write the failing tests:** `now_in_a_linked_worktree_writes_the_worktree_entry_and_lists_it` (Review Focus 5; CLI and MCP route, one each); `add_in_a_linked_worktree_lands_in_the_worktree_and_a_list_there_shows_it`; `a_batched_box_in_a_linked_worktree_is_still_refused` (both routes); `a_linked_worktree_on_a_checkout_that_has_not_opted_in_is_still_refused_naming_the_main_checkout` (the four CLI refusal tests keep passing on that path); `close_supersede_reaffirm_promote_and_end_in_a_linked_worktree_write_the_worktree_files`. Rewrite the module and doc comments that say a box write never runs in a linked worktree.
- [ ] **Step 2: Run them** — `… cargo test --lib cli::boxes`, `… tools::memory`. Expected: FAIL.
- [ ] **Step 3: Implement** R7. Read `batch.rs`, `pending.rs` and `flush.rs` first and state in the report why an unbatched write needs no record outside the checkout; if it does, stop and report instead of guessing.
- [ ] **Step 4: Run the tests again** — expected PASS; also `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --test cli_box` for the flush and sweep tests.
- [ ] **Step 5: Commit** — `feat(boxes): box writes from a linked worktree on an opted-in checkout resolve in the worktree; batched boxes keep the refusal (E6a Task 6)`.

### Task 7: Guide text, measurement, gate (E6a)

**Files:**
- Modify: `src/prompts/guides/librarian-runtime.md` and `src/prompts/guides/librarian.md` (what a write on an opted-in checkout does and does not touch); `docs/manual/src/concepts/artifact-cli.md` if it states the old behaviour
- Create: `docs/research/data/2026-11-2x-e6a-derived-writes.txt` (run date in the name)

- [ ] **Step 1:** State in one or two sentences per guide: on an opted-in checkout `create`, `update`, `delete` and box writes resolve keys over the derived index, write files only, and work in a linked worktree (not for batched boxes); typed events, params and link rows stay in the old catalog. Run `… cargo test --lib prompts`.
- [ ] **Step 2: Measure.** On a scratch opted-in checkout under `/dev/shm`: p50/p90 of 10 runs of `update` by key, old arm against derived arm (the derived arm opens the index per call: `read_fresh` may refresh), the old-catalog row count before and after a create, update and delete (must not change on the derived arm), and one box `now` from a worktree. Record method, commands, numbers and blind spots (`docs/PROBES.md`); never claim more than the numbers show.
- [ ] **Step 3: Commit** guide and data file.
- [ ] **Step 4: Gate** — `TMPDIR=/dev/shm ./scripts/gate.sh` in the background, plus the server-stack clippy by hand. Then the E6a whole-branch review and one fix wave, as in E5c.

## E6b — the typed actions, doctor and the indexer (re-measured after E6a)

Each task below keeps the shape of the E6a tasks (failing tests first, derived arm gated by `derived_checkout`, old arm byte-identical, a `…writes_exactly_as_before` test). The first step of the first E6b dispatch is a fresh seam scout of the tree E6a leaves.

### Task 8: `append_entry` allocates from the file under one lock (R9)

**Files:** `src/librarian/tools/append_entry.rs`, `src/librarian/catalog/augmentation.rs` (the old allocators stay for the old arm), `src/librarian/catalog/dual_write.rs`, `src/cli/write_lock.rs`, `src/agent/write_guard.rs`.
**Interfaces:** produces `file_allocator::allocate(text, prefix) -> Allocation{ n, body_max, frontmatter_max }` (no `reserved_max` on the derived arm) and one lock helper both routes take. Tests to pin (names from the E6b scout): the three-input response minus `reserved_max`; `allocate_entry_id_never_reissues_an_id_the_archive_still_defines` re-run against the file allocator (the mark is the only memory; the test must still pass); index rows count as claimed ids; the refusals before any write (undeclared or uncitable prefix, missing anchor, partial section trio, malformed `**Valid:**`, unresolvable cite); the refusals name no absolute path; adoption re-specified by the file alone (a retry with the same title, body and cites adopts the orphan section; test `a_retry_after_a_lost_response_adopts_the_section_it_finds`); two `append_entry` calls from the MCP and the CLI on one ledger never share an id (a two-process test); the worktree rule expressed on paths (`refuse_allocation_off_the_main_ledger` for a derived checkout: allocate in the session's checkout; a worktree ledger gets its own mark, git merges the conflict). The flat trackers are not migrated first (D5).

### Task 9: `event_create` on the derived index (R10)

`event_create` resolves its `id`, `also_mutates[]` and a `superseded_by` target through `resolve_for_write`; names twin targets from the index (`twin_mutates_forms` today reads old rows); creates the old row through `ensure_old_row` for the row it keeps; the twin rules and every refusal stay. Tests: the spec-drift `verdict` on an unflagged spec still records the row and answers `text_twin: "skipped: not a single-writer document"`; a note on a `single_writer: true` document writes the twin; `state_at` and `event_list` both see a row-only event? (they do not agree today: the plan records the disagreement as a residual and does not fix it here).

### Task 10: `link` and `augment` / `update_entry` (R12)

`link`: both key fields through `resolve_for_write`; the relation line and the `status: superseded` write stay file edits in the session's checkout; the `links` row and the `superseded_by` event row go through `ensure_old_row`; `grammar_form_of` naming reads the index. `augment` and `update_entry`: resolve through `resolve_for_write`, `ensure_old_row` for the params row, sidecar write-through unchanged. Tests per action: no old row for a document that never needs one; the typed store is written when it is needed.

### Task 11: Doctor checks on a derived checkout (R12)

The catalog-only identity checks listed in R12 report `not_run` with the reason on a derived checkout; `summary.not_run` names them; the population scans keep their derived path. Test: the doctor output of an opted-in checkout lists the checks as not run and finds no row-based problem it used to invent; a checkout that has not opted in is unchanged.

### Task 12: The old indexer stops while the whole umbrella reads derived (R11)

`reindex` and `librarian/mod.rs:844` skip the old phase for a checkout only when every member of every umbrella containing it is opted in (`scope::derived_members` over each umbrella). Tests: a mixed umbrella keeps indexing its opted-in member; a fully opted-in umbrella and a solo opted-in checkout stop; `status` and `find` at umbrella scope answer from derived in the stopped case. Residual E5c items (status sees only the session checkout, umbrella all-or-nothing) are decided here or re-filed.

### Task 13: Skills (D10), guides, measurement, gate (E6b)

Update `reconnaissance`, `tracker-hygiene` and `spec-drift` in `claude-plugins` (`codescout-companion/skills/`) in the same release: the lines the E6b scout lists (`SKILL.md` and `references/` of reconnaissance, `:18-62,103,112-126,413-428` of tracker-hygiene, `:68-71` of spec-drift and `spec-drift.test.sh:24`), the `docs/TAXONOMY.md` recipes and the recipe-check tests in `append_entry.rs`. Measure append and event latency on a scratch opted-in checkout. Gate, whole-branch review, one fix wave. Push only on the operator's word.

## Left to the implementer

- Exact refusal wording of `resolve_for_write` (house style of the neighbouring read refusals, no `reindex`).
- Whether `WriteTarget` carries the full `DocumentRow` or a trimmed copy.
- File layout of `old_row.rs` and `write_target.rs` if the plan's file list grows a file past what one reader can hold.

## Self-review notes

- Spec coverage: D3 (opt-in only) is the Global Constraints' first line and every `…writes_exactly_as_before` test; D4 is R5 and Task 2; D5 is R9 and Task 8; D6 (revised) is R10 and Task 9; D7 is the two-slice structure; D8 is not touched (E7); D10 is Task 13.
- Types: `WriteTarget`, `resolve_for_write`, `ensure_old_row` and `DERIVED_WRITE_ACTIONS` are defined once (Tasks 1, 4, 2) and used with those names.
- Honest limits: E6b tasks are outlines, not code-level tasks, because E6a changes the contracts they build on; the plan says so and gates on a fresh scout. Task 4 Step 1 verifies the foreign-key assumption behind R4 instead of asserting it. Task 6 Step 3 stops and reports if an unbatched write needs a record outside the checkout.
