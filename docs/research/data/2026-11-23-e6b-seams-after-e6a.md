# E6b seams after E6a (two read-only scouts, re-measure before the E6b plan rewrite)

Tree: `080908d9c` (integration after E6a), worktree `.worktrees/e6b-derived-writes-20261123`. Scout A covers Tasks 7-10, scout B Tasks 11-13, the E6a residuals, latency and merge exposure. The controller re-checked: one production old-indexer call (`tools/reindex.rs:489`; `reindex_cli` is `#[cfg(test)]`), the door skip only for `field == "id"` (`doc_ref.rs:124`), the foreign keys of `artifact_link` (`schema.sql:34-35`) and `event_edges.dst_artifact_id` (`:118`), and that `080908d9c` is the merge base with experiments (367 commits ahead; `create.rs`, `append_entry.rs`, `doctor.rs`, `indexer.rs`, `augmentation.rs` changed there).
Previous scout: `docs/research/data/2026-11-23-e6-seams-e6b.md` (tree `47cbdba84`).

# Part A — typed verbs (Tasks 7-10)

## E6b seam scout A (tree after E6a)

Tree: `/home/marius/work/claude/codescout/.worktrees/e6b-derived-writes-20261123`, branch `feat/e6b-derived-writes-20261123`, HEAD `080908d9c`. Every path below is relative to that tree. Every file:line was read this session with codescout tools unless marked UNVERIFIED. `~` before a line means the line was counted inside a range read, not grep-hit.

### E6a base (what E6b builds on)

- `derived_writes_open(ctx) -> Result<Option<&CurrentProject>>` — `src/librarian/tools/mod.rs:217-230`. `None` when `ctx.derived_writes_off`; an opt-in error is logged and read as `None` (old arm). `derived_checkout` — `mod.rs:185-195` (`ctx.derived == Checkout` + `guard::opted_in(git_root)`).
- `WriteTarget { rel_path, abs_path, key: Option<String>, row: query::DocumentRow, old_id }` — `src/librarian/tools/write_target.rs:39-56`. `abs_path = project.git_root.join(rel_path)` (`:~104`). `old_id` has `old_id_for` semantics: in a worktree session with no worktree row it is the hash of the MAIN path (`doc_ref.rs:513-574`, `OldIds::id_for` `:536-541`).
- `WriteResolution::{Derived(WriteTarget), OldArm}` — `write_target.rs:63-68`. `resolve_for_write(ctx, project, field, text)` — `write_target.rs:85-121` (`read_fresh` then `resolve_for_read`; a key never goes to `OldArm`, `:~113-115`).
- `DERIVED_WRITE_ACTIONS: [&str; 2] = ["update", "delete"]` — `src/librarian/tools/doc_ref.rs:55`.
- Door skip: `resolve_doc_refs` (`doc_ref.rs:96-143`) skips only when `field == "id"` and the action is in `DERIVED_WRITE_ACTIONS` and the gate is open (`:~124-130`). The `event_create` nested refs (`event.also_mutates[i]`, `superseded_by` `payload.target_artifact_id`) are resolved UNCONDITIONALLY through the old resolver (`:~132-136` → `resolve_event_refs` `:173-204` → `resolve_one(.., KeyUse::Write)`).
- `refresh_old_row_if_present(ctx, &WriteTarget) -> Result<bool>` — `src/librarian/tools/old_row.rs:43-84` (one `UPDATE` by `abs_path`; never inserts). `row_id_at(cat, abs_path)` — `old_row.rs:21-30`.
- Verb pattern (`update`): gate + `resolve_for_write` at `update.rs:~584-603`; `OldArm` re-resolves with `doc_ref::resolve_one`; derived body `call_derived` `update.rs:847-998`. The worktree test of R13 is `project.main_root.is_some()` (`update.rs:~868`). `catalog_only_fields` `update.rs:807-827`.
- `name_the_target` — `src/librarian/tools/artifact.rs:243-310` (plan says `:243-255`). It looks the passed id up with `worktree::peek_write_target` + `artifact::get` (`:~245-252`); a KEY left unresolved by the door gives `artifact::get(key) = None` and the result is returned unchanged. `write_target_id` (`artifact.rs:204-221`) maps `append_entry|update_entry|augment` → `id`, `link` → `dst_id` (superseding) or `src_id`; it builds a LOCAL `struct WriteTarget { id }` (`artifact.rs:198-202`), a name clash with `write_target::WriteTarget`.

### Task 7

#### Flow of `create` today
- `create::call` (`src/librarian/tools/create.rs:384-445`): `collection` → `create_lifecycle::entry_mode`; `kind == "collection"` → `collection_mode`; else plain → `write_new(.., WriteMode::Plain)` (`:436`). Entry and collection creates use `WriteMode::Exclusive` (`create_lifecycle.rs:297`, `:520`).
- `write_new` (`create.rs:590-795`), step by step, and what each needs:

  | step | line | needs |
  |---|---|---|
  | `resolve_base_dir` (`current_project.abs_path`, or a workspace root for `repo=`) | `:597`, fn `:449-486` | neither |
  | `guard_temp_workspace_write(&base_dir, &ctx.catalog.lock().conn, ..)` | `:600` | catalog conn (only to find `catalog.db`'s path, `temp_write_guard.rs:62-90`) |
  | `normalize_rel_path` + `validate_rel_path` | `:~609-610` | file |
  | `full.exists()` → Plain: `path exists: {full.display()}` (ABSOLUTE path); Exclusive: rel | `:613-618` | file |
  | `refuse_write_through_symlink` | `:624` | file |
  | `refuse_catalogued_path_outside_repo(managed_roots, ..)` | `:633` | file |
  | `id = artifact_id_from_abs(&full)` | `:638` | — |
  | `reject_reserved_extra_keys` | `:~639` | pure |
  | `refuse_taken_prefixes(&ctx.catalog.lock().conn, &full, claimed_prefixes(extra))` | `:642` | ROWS (path list) + disk (frontmatter) |
  | `reject_body_leading_frontmatter`, `requirements::enforce_on_create` | `:647`, `:650` | pure / file |
  | frontmatter render with `id: Some(id.clone())` (Compose only; `Content::Rendered` carries no `id:`, `:500-506`) | `:678` | pure |
  | `protected_files::check_write` | `:696` | pure |
  | `ArtifactRow` build | `:~699-715` | — |
  | Plain: lock, `unchecked_transaction`, `artifact::upsert_and_mint_slug`, `finalize_in_tx`, `write_new_utf8` inside the tx, commit (remove file on failed commit) | `:735-737`, `:~758` | ROW + file |
  | Exclusive: `insert_and_create_exclusive_with` (`insert_new` + `ensure_slug` + `finalize_in_tx` in one tx, then `create_new`; take the row back on failure) | `:~763-767`, fn `:858-893` | ROW + file |
  | result: `derived_checkout_for_result` + `written_names` → `{id, key, rel_path}`; else `{id, abs_path, key, rel_path}` | `:773-794` | git |

- `upsert_and_mint_slug` lives in `src/librarian/catalog/artifact.rs:418-422` (= `upsert` `:137-187` + `ensure_slug` `:350-407`), not in create.rs.
- `finalize_in_tx` (`create.rs:534-580`): `augmentation::upsert` when `augment` is set; then `worktree::ensure_registration(cat, cp)` for ANY current project (`:~576-578`), a no-op unless `cp.main_root` is `Some` (`worktree.rs:100-111`).
- Where a derived arm would branch: after `protected_files::check_write` (`create.rs:696`), replacing the row block (`:698-770`); plus file-only replacements for `refuse_taken_prefixes` (`:642`) and the absolute-path refusal (`:613-617`), and `guard_temp_workspace_write` (`:600`) made conditional. One branch inside `write_new` covers all three create forms.
- `create` is not in `key_fields` (`doc_ref.rs:61-69`), so the door does nothing for it; `DERIVED_WRITE_ACTIONS` need not list it.

#### `artifact::insert_new`
- Exists: `src/librarian/catalog/artifact.rs:205-259`. Plain `INSERT`, no `ON CONFLICT`; a PK or `abs_path` UNIQUE clash with the row present is `InsertError::Exists` (`:191-197`), nothing changed. Used today only by the Exclusive create (`create.rs:~868`). It does NOT mint the slug; `insert_and_create_exclusive_with` calls `artifact::ensure_slug` after it (`create.rs:~873`). `delete_inserted` (`artifact.rs:264-269`) is the take-back.

#### `id:` in frontmatter and doctor
- Plain create writes `id: <artifact_id_from_abs(base_dir.join(rel_path))>` (`create.rs:638`, `:678`). `base_dir` is `current_project.abs_path` (`create.rs:~474-484`): in a worktree session the WORKTREE path's hash, equal to the row's id (row `abs_path = full`).
- Doctor: `check_frontmatter_id_matches_catalog(door, id, abs_path)` (`src/librarian/tools/doctor.rs:4093-4172`) compares the file's declared `id:` with the ROW's id. It abstains when: no `id:` at all; missing file; unparseable frontmatter; a file inside a linked worktree declaring its MAIN twin's id (`worktree_twin_id`, `doctor.rs:3737-3744`, = `artifact_id_from_abs(<main_root>/<rel>)`). Otherwise `frontmatter_id_is_not_a_catalog_id` (not 16-hex) or `frontmatter_id_mismatch`.
- Consequence for a derived create in a worktree, with `ensure_old_row` writing the session row (id = hash of the worktree path, R4):
  - `id:` = hash(worktree path) (today's value): matches the worktree row; after merge to main the file declares a worktree hash while main's row is hash(main path) → `frontmatter_id_mismatch` (the 2026-09-05 class the doctor comment cites).
  - `id:` = hash(main path) (= `WriteTarget.old_id` / `old_id_for` with no worktree row): excused in the worktree by `worktree_twin_id`, and matches main's row after merge.
  - no `id:`: doctor abstains; entry/collection creates already write none (`create.rs:500-506`); E6a's derived `update` mints none either (`call_derived` doc, `update.rs:~833`).
  The plan must pick one; the second and third survive a merge, the first does not.

#### Key uniqueness today
- Entry and collection creates: `check_key(root, rel_path, key, owner)` (`src/librarian/tools/create_lifecycle.rs:177-230`) is ALREADY file-only: `list_checkout_paths(root)` (git, tracked + untracked, not ignored) + `key_space::load(root)`; refuses a taken path and every other holder of the key. Called in `entry_mode` (`create_lifecycle.rs:~271`). Race: two parallel creates can both pass it (`NewArtifact.key_is_unique` doc, `create.rs:~524-529`, bug `2026-11-14-lifecycle-create-checks-key-uniqueness-then-writes-...`).
- Plain create: NO key check. A shared key is allowed; the result only counts holders (`written_names(.., key_is_unique=false)`, `mod.rs:728-772`, `key_holders_in_checkout`).
- So "key check against the files for entry creates" needs no new code; the only row-based uniqueness in create is the path/id clash settled by `insert_new` (Exclusive) or the tx rollback (Plain).

#### Entry-prefix reader from disk
- No `entry_prefix` in `src/librarian/derived/**` (grep, 0 matches); `DocumentRow` has no prefix field (`derived/query.rs:23-40`).
- `prefix_owners_under(conn, root)` (`src/librarian/catalog/augmentation.rs:1475-1509`) already reads each document's frontmatter FROM DISK (`ReadDoor::text`, `claimed_prefixes`), but takes its path list from the old catalog (`SELECT abs_path FROM artifact`). A derived version only needs another path source: `derived::query::documents(conn)` (`query.rs:97-101`) joined to `git_root`. Precedent: `scan_entry_prefix_declared_twice` (`doctor.rs:5234-...`) reads frontmatter from disk over `scope.documents(..)` (the derived population on a derived checkout).
- The refusal text with rel paths already exists: `refuse_taken_prefixes_shown(conn, declaring, prefixes, show)` (`augmentation.rs:1536-1666`); `claimed_prefixes` `:1452`; `SHARED_ENTRY_PREFIXES` exempt.

#### Other facts for `ensure_old_row`
- The old arm's worktree shadow id is `artifact_id_from_abs(<worktree root>/<rel>)` (`worktree::shadow_coordinates`, `worktree.rs:117-131`), seeded from the MAIN row's metadata (`resolve_write_target` `worktree.rs:239-315`), and the fork also copies the augmentation, writes a `worktree_fork` event and a `worktree_of` link. `ensure_old_row` per R4 = hash of `WriteTarget.abs_path` (NOT `WriteTarget.old_id`, which is the main path's hash in a worktree), metadata from `WriteTarget.row`, `insert_new` + `ensure_slug` + `ensure_registration`.
- `write_new_utf8` is stage + `rename_no_clobber`, not `create_new` (`src/util/fs.rs:683-691`); `AlreadyExists` means the path is occupied.

### Task 8

#### Allocators and their inputs
- Prose: `augmentation::allocate_entry_id_with_cites(cat, artifact_id, id_prefix, section, cites)` (`augmentation.rs:1854-2134`; wrapper `allocate_entry_id` `:2137-2144`). Inside one `IMMEDIATE` tx: `SELECT abs_path FROM artifact WHERE id` (unknown id refused); `ReadDoor::text_for_write`; `declared_prefixes_from_frontmatter` (`:1377`), refusals for no/other prefix; `body_max` from `body_claimed_indices(body, prefix)` (`:2712`, headings + index-row leading cells); `frontmatter_max` = `dual_write::frontmatter_mark` (`dual_write.rs:102-105`); `reserved_max` = `entry_reservation.max_allocated` (`:~1962-1968`); `resolve_cites(&tx, ..)` (`:2640-2676`, reads OLD rows through `resolve_cite_ref` `:2550` and `cite_text::grammar_form_of`); adoption `find_unrecorded_section(doc, prefix, title, body, |n| reserved_max >= n)` (`:~1983-1987`; fn `dual_write.rs:281-297`); `next = max(body+1, reserved+1, mark+1, 1)` (`:~1992-1999`); `INSERT .. entry_reservation .. ON CONFLICT` (`:~2001-2009`); `entry_cite` `origin='write'` rows with `ensure_slug` (`:~2013-2029`); `write_entry_into_ledger(&tx, ..)` (`dual_write.rs:120-183`: one `write_catalogued_file` of mark + section + index row, then `record_written_file(tx, ..)` `dual_write.rs:45-68`, an `UPDATE` that is a no-op without a row); `commit_after_file_write` (`dual_write.rs:306-319`).
- Params: `augmentation::append_entry` (`augmentation.rs:844-...`): refuses with no augmentation (`:866-871`); `next = max(params_next, body_max+1, committed_mark+1)` (`:~983-987`); adoption predicate = "token already in params" (`:~970-975`); no `entry_reservation`.
- The file write happens with the catalog mutex AND the SQLite tx held (the tx is the race guard). A derived arm under E4a-R20 cannot reuse `write_entry_into_ledger` as is (it takes a `Transaction`); the pure parts are reusable: `upsert_int_line` + `splice_pending_section` (`augmentation.rs:2458`), `render_pending_section` (`:2421`), `body_entry_heading_level` (`:2906`), `body_claimed_indices` (`:2712`), `frontmatter_mark`.

#### `refuse_allocation_off_the_main_ledger`
- `src/librarian/tools/append_entry.rs:100-129`, called at `:312` (prose) and `:472` (params), BEFORE `resolve_write_target` (`:350`, `:473`). Checks, all on old rows: `artifact::get(cat, id)` (unknown id → Ok); `worktree::is_main_checkout_artifact(cp, row.abs_path)` or `is_worktree_shadow` → refuse "id allocation is not supported from a worktree checkout"; `worktree::has_fork_record(cat, row)` → refuse "on a worktree's copy of a ledger". Hints name `workspace=<main root>`.

#### How the door resolves `append_entry`'s `id` today on an opted-in checkout
- `append_entry` is not in `DERIVED_WRITE_ACTIONS` (`doc_ref.rs:55`), so `resolve_doc_refs` → `resolve_one(ctx, "id", text, KeyUse::Write)` (`doc_ref.rs:241-274`) → `cite_text::document_id_of` over OLD rows (main root + worktree overlay in a worktree session). Pinned by `doc_ref.rs` tests `resolve_doc_refs_leaves_gets_id_alone_only_when_the_derived_read_is_active` (`:2522-2569`, asserts `append_entry` → `"id-conv"`) and `a_write_by_a_derived_unique_key_is_refused_while_its_old_rows_are_two_none_or_gone` (`:2185`, lists `append_entry` and `event_create` under the OPEN gate, `:~2222-2226`). Both change in Tasks 8 and 9.

#### Locks today
- MCP: `CodeScoutServer::acquire_write_guard_if_writing` (`src/server.rs:1106`) takes the project's in-process async mutex + flock on `<project root>/.codescout/write.lock` (`agent/write_guard.rs` `acquire` `:229-308`, `open_lock_file` `:330-366`) for every write call (`librarian_call_is_write`, `librarian/adapter.rs:369`); then the tool body runs; inside it the catalog `parking_lot` mutex, then SQLite `IMMEDIATE`.
- CLI: `cli/call.rs` `run_tool` (`:482-495`) takes `write_lock::take(ctx, ..)` (`cli/write_lock.rs:56-74`; root = `lock_root(cp)` = nearest dir with `.codescout/project.toml` up to the git root, `:32-49`) then the SAME tool body. `cli/write_lock.rs:11-14`: MCP and CLI can lock different files; "Plan E's per-ledger file lock is the fix".
- No ledger lock exists: grep `ledger\.lock|ledger_lock|LedgerLock` in `src/**/*.rs` hits only `server.rs` `live_ledger` (the guide-hint ledger, unrelated).
- `open_lock_file` hardcodes `write.lock` (`write_guard.rs:~333`) and `holder_record_path` hardcodes `write.lock.holder` (`:202-204`): a ledger-lock helper needs a name parameter. flock is per open file description; a second `open_lock_file` of the same path in one process contends (`acquire_times_out_on_cross_process_contention`, `write_guard.rs:391-423`).
- Both routes run the same tool body after their project lock, so one helper called inside `append_entry`'s derived arm gives "project lock, then ledger lock" on both routes.
- `.gitignore` ignores `.codescout/write.lock` and `.holder` (`.gitignore:137`, `:142`) and their `crates/*` twins (`:84-85`); a new `.codescout/ledger.lock` needs both rules or `tests/hook_config.rs:710` `every_root_codescout_ignore_rule_has_its_crates_twin` reds, and every OTHER opted-in repository shows it as untracked.

#### Tests named in the outline

| outline name | exists? |
|---|---|
| `allocate_entry_id_never_reissues_an_id_the_archive_still_defines` | yes, `augmentation.rs:5457` (deletes the reservation, relies on the mark) |
| `a_retry_after_a_lost_response_adopts_the_section_it_finds` | NO (new) |
| `reservation_reports_all_three_derivation_inputs` (three-input response) | yes, `tools/append_entry.rs:1064` |
| refusals before any write | names from the pre-E6a scout (`an_undeclared_anchor_refuses_by_name_and_writes_nothing`, `an_index_row_without_its_anchor_is_refused_and_names_the_missing_half`, `append_refuses_an_id_prefix_that_cannot_be_cited`); UNVERIFIED in this tree |
| refusals name no absolute path | `the_allocators_refusals_never_name_an_absolute_path`, `augmentation.rs:7329` |
| worktree | `prose_allocation_is_refused_from_a_worktree` `append_entry.rs:1592`, `prose_allocation_is_allowed_on_a_worktree_born_ledger` `:1834` |
| two-process MCP+CLI | none; the only concurrency test is `allocate_entry_id_serializes_across_independent_connections` `augmentation.rs:5659` (two threads, two connections) |
| adoption today | `a_prose_retry_with_no_later_reservation_adopts_the_section` `:7278`, `a_recorded_section_is_never_adopted` `:7475` |

### Task 9

- `event_create::call` (`src/librarian/tools/event_create.rs:458-719`). `id` arrives via `flatten_event_args` (`artifact.rs:29-47`) as `artifact_id`, already resolved by the door through old rows; nested refs too (`doc_ref.rs:~132-136`, unconditional).
- Then `worktree::resolve_write_target` (`:463`, forks in a worktree); per-process per-id tokio mutex `write_locks().lock_for(artifact_id)` (`:467`, registry `:114-133`); `resolves_intent_event_id` checks `SELECT kind FROM events` + `event_edges::incoming_by_rel` (old rows, `:~476-502`); default parent `events::latest_for_artifact` (`:511`); `apply_payload_to_frontmatter` for `status_change`/`field_patch` (`:516`, fn `:254-310`) → `update::write_field_to_frontmatter(ctx, artifact_id, ..)` (`update.rs:1518-1588`), which needs the ROW for the path, holds the catalog lock across the file write, and names `full.display()` in its refusals.
- Row building: `superseded_by` → `links::LinkRow{src, dst: payload.target_artifact_id, rel: "supersedes"}` (`:~531-547`); edges `parent`, `triggered_by`, `mutates` (one per `also_mutates`), `resolves`.
- One tx (`:603`): `sources::upsert_with`, `links::insert_with`, `events::insert_with`, `event_edges::insert_many_in_tx`; then the twin INSIDE the tx and the lock: `single_writer_target(ctx, &cat, artifact_id, kind)` (`:626`, fn `:405-434`: `twin_kind_refusal`, `artifact::get` for the path, `ReadDoor::text`, `event_text::twin_home_refusal` `catalog/event_text.rs:478`); `twin_mutates_forms(&cat, &doc.path, &mutates_ids)` (`:628`, fn `:439-456`, `cite_text::grammar_form_of` over OLD rows); `splice_event`; `write_catalogued_file` (`:655`); `record_written_file`; `tx.commit` (`:691`, `TwinWrite::undo` on failure); then `observations::insert` for `note` (`:707`).
- Foreign keys (`Catalog::open*` set `foreign_keys = ON`, `catalog/mod.rs:784,797,821`): `events.artifact_id → artifact(id)` (`schema.sql:79`); `event_edges.src_event_id/dst_event_id → events(id)`, `dst_artifact_id → artifact(id)`, `dst_source_id → sources(id)` (`schema.sql:116-119`); `artifact_link.src_id/dst_id → artifact(id)` (`schema.sql:34-35`); `artifact_observation.artifact_id → artifact(id)` (`schema.sql:54`). So the event insert needs a row for the document, a row for EVERY `also_mutates` target, and for `superseded_by` a row for the target too.
- `augment` calls `event_create::call` directly (not through the door) with `artifact_id: a.id` for the gate-check note (`augment.rs:528`): a derived `event_create` arm sees a hex id there.
- Old-arm tests: `note_event_round_trip` `:759`, `a_note_on_a_single_writer_document_gets_a_section_and_a_row` `:1236`, `a_note_on_an_unflagged_document_keeps_only_the_row` `:1301`, `event_create_superseded_by_creates_link` `:921`, `a_mutates_target_inside_the_key_space_is_written_as_its_key` `:1809`, `a_mutates_target_outside_the_key_space_skips_the_twin_and_keeps_the_row` `:1824`, `concurrent_calls_on_same_artifact_chain_not_fan` `:1064`, `a_failed_commit_restores_the_file` `:1585`.

### Task 10

#### `link` (`src/librarian/tools/link.rs`)
- Keys: `src_id`, `dst_id` (`doc_ref.rs:67`), resolved by the door through old rows; the E6a skip covers only `field == "id"` (`doc_ref.rs:~124`).
- `call` (`:146-350`): under one lock: `require_shadow_file` for a superseding dst, `shadow_file_missing(src)`, `resolve_write_target(src)` (fork), `artifact::get(src)`; for superseding `resolve_write_target(dst)`; `artifact::get(dst)` (refuses an unknown dst even for a plain link) (`:~160-192`). `places_as_entry(dst.abs_path)` refusal. Preflight `plan_relation_line` (`:55-101`: `artifact::get(src)` `:~66`, `grammar_form_of(&cat.conn, root, dst_id)` `:72` over OLD rows, `ReadDoor::text_for_write`, `splice_relation`). FILE writes: `write_field_to_frontmatter(dst, status=superseded)` (`:223`); the relation line via `write_catalogued_file` inside the tx with the lock held (`:~237-262`). ROW writes: `links::insert_with` (`:284`), then for supersedes `artifact::upsert(&cat, &dst)` (`:303`) and a best-effort `events::insert` of `superseded_by` on src (`:305`).
- `artifact_link` FKs need rows for BOTH src and dst (`schema.sql:34-35`).
- Old-arm tests: `a_link_writes_a_relation_line_and_a_row` `:907`, `basic_link_insert` `:680`, `supersedes_writes_the_new_status_to_the_dst_file` `:594`, `link_supersedes_emits_event` `:734`, `supersedes_from_a_worktree_session_writes_the_shadow_and_not_the_main_file` `:403`; `artifact.rs:860` `a_link_names_the_row_whose_file_it_wrote_for_each_rel_in_and_out_of_a_worktree`.

#### `augment` (`src/librarian/tools/augment.rs`)
- `call` (`:327-543`): `params_path` read; `resolve_write_target` + `augmentation_sidecar::preflight_write_through(&cat, &a.id)` (`:~412-416`); merge path (`augmentation::merge_params`, `process_goal_tracker_merge` `:126-204`); replace path `create_or_replace_augmentation` (`:209-278`: `artifact::get` refuses an unknown id `:~219`, `augmentation::upsert`, `sidecar_write_through` `:65-120`); gate-check note via `event_create::call` (`:528`).
- Files vs rows: the sidecar under `docs/augmentations/` is the file (keyed by the ROW's `abs_path`, `augmentation_sidecar.rs:79-92`; `declared_target` `:280-302` reads `artifact::get`); `params` and the augmentation row are catalog-only. `artifact_augmentation.artifact_id → artifact(id)` (`schema.sql:137`), so a replace on a document with no row needs a row.

#### `update_entry` (`src/librarian/tools/update_entry.rs`)
- `call` (`:~73-90`): `arm_write_roots`, `resolve_write_target`, `augmentation::update_entry` (`augmentation.rs:386-...`), which refuses when the document has no augmentation (`augmentation.rs:440-444`). The file side is the snapshot-row resync (FILE write) inside that function.
- An artifact row without an augmentation is useless here: `ensure_old_row` cannot make `update_entry` (or `append_entry`'s params path, refusal `augmentation.rs:866-871`) work; only an existing augmentation can.

#### `grammar_form_of`
- `src/librarian/catalog/cite_text.rs:62-155`: target path via `target_of(conn, dst_ref)` (old row), key-space + duplicate check over `population_of(conn, ..)` (old rows), qualifier by repository. Callers in scope: `link.rs:72`, `event_create.rs:439-456`, `augmentation.rs:2640-2676` (cites). On the derived arm a resolved `WriteTarget` already gives `[[key]]` (`resolve_for_write` refuses a shared key); a keyless target has no form.

### Test fixtures

- `src/librarian/derived/testkit.rs`: `opted_in(files) -> (TempDir, root)` `:186-196`; `linked_worktree(files) -> (TempDir, main, wt, CurrentProject)` `:201-234` (`git worktree add` at `<main>/.worktrees/feat`, project via `current_project::resolve`); `committed_checkout` `:158-182`; `git`, `git_exit`, `clone_repo`.
- `src/librarian/tools/testfixture.rs`: `plain(root) -> CurrentProject` `:51-58`; `derived_ctx(project, rows) -> ToolContext` `:63-84` (root `r` = git root, `with_derived_reads`, asserts the gate precondition); `id_at(root, rel)` `:86-88`; `break_derived_index(root)` `:103-117`; `BROKEN_INDEX_REFUSAL` `:120`; `repo_with_worktree` `:34-42`.
- `TestToolContextBuilder::with_derived_reads` / `with_derived_writes_off` — `src/librarian/tools/mod.rs:330`, `:336`.
- Per-file helpers duplicated in E6a test files (candidates for `testfixture`): `ctx_writes_off(project, rows)` `update_derived_tests.rs:40-54`; `ctx_with(project, rows, store, writes_off)` `delete_derived_tests.rs:49-73`; `not_opted_in(files)` `update_derived_tests.rs:612-617` and `delete_derived_tests.rs:717-722`; `row(root, rel, kind)`, `count(ctx, table)`, `event_kinds(ctx)`, `old_row(ctx, root, rel)` (`update_derived_tests.rs:28-97`).
- Shape to copy: `a_checkout_that_has_not_opted_in_writes_exactly_as_before` (`update_derived_tests.rs:623-682`, `delete_derived_tests.rs:728-786`): three legs: not opted in; opted in + writes off; worktree + writes off (old arm forks). `refusals_name_no_absolute_path` (`update_derived_tests.rs:540`, `delete_derived_tests.rs:610`). Review Focus 5 test `a_typed_write_after_a_create_and_a_derived_update_still_resolves` (`update_derived_tests.rs:437-478`) asserts `count(artifact) == 2` "create keeps writing its row" and that `event_create`/`link` by key succeed through rows.

### Plan drift

1. Task 7 vs R11/Task 12. Task 7 says the derived `create` stores a row through `ensure_old_row` "only when `art.augment` is set", so an opted-in `create` stops writing its row in Task 7. R11 and Task 12 say create's row writes stop only when every umbrella member is opted in, together with the old indexer. The code writes the row unconditionally (`create.rs:735`, `:~763`), and the E6a pin `update_derived_tests.rs:~450` (`count(artifact) == 2`, "create keeps writing its row") would red. Task 7 must keep the row (through `ensure_old_row`) until Task 12, or Task 12 merges into Task 7.
2. `ensure_old_row(ctx, &WriteTarget)` does not fit `create`: a `WriteTarget` comes only from `resolve_for_write` over the index (`write_target.rs:85-121`), and a just-created file is in no index until the next `read_fresh`. The signature needs `(abs_path, rel_path, metadata)`, or create builds a `WriteTarget` after its write.
3. R4 "the id the old arm would write for that session": `WriteTarget.old_id` is the MAIN path's hash in a worktree with no worktree row (`doc_ref.rs:536-541`, `:568-574`). `ensure_old_row` must hash `WriteTarget.abs_path` (as `shadow_coordinates`, `worktree.rs:117-131`), never use `old_id`. It must also mint the slug (`ensure_slug`, as `create.rs:~873`): `entry_cite.src_slug → artifact(slug)` (`catalog/mod.rs:335-336`).
4. Task 7 "key check against the files for entry creates" already exists: `check_key` is file-only (`create_lifecycle.rs:177-230`). Plain create has NO key check. The only row-based uniqueness in create is the id/path clash.
5. Task 7 "`write_new_utf8` (`create_new`)": it is stage + `rename_no_clobber` (`util/fs.rs:683-691`); `create_new` is the Exclusive path's `OpenOptions` (`create.rs:~880-884`). Both answer `AlreadyExists` for an occupied path.
6. Task 7 does not state which `id:` the derived create writes. Today: hash of `current_project.abs_path/rel` (`create.rs:638`, `:678`). Only "main-path hash" or "no `id:`" survive a worktree merge without `frontmatter_id_mismatch` (`doctor.rs:4093-4172`, `:3737-3744`).
7. Task 7 omits the monorepo-subproject case: `create`'s `rel_path` is relative to `current_project.abs_path` (`resolve_base_dir`, `create.rs:~474-484`), while `WriteTarget.rel_path` and the index are relative to `git_root`. It also omits `repo=` (a workspace root that may be another repository, `create.rs:449-473`).
8. Task 7's "path exists" refusal: the Plain arm formats `full.display()` (`create.rs:615`, again `:~742`); the Global Constraints name it, Task 7's interface list does not.
9. Door: the E6a skip tests `field == "id"` only (`doc_ref.rs:~124`). Task 10 (`link`'s `src_id`/`dst_id`) needs the skip widened to the action's `key_fields`; Task 9 needs `resolve_event_refs` (`doc_ref.rs:~132-136`) gated too, or the nested `also_mutates`/`target_artifact_id` keys still resolve through old rows and refuse a document with no row.
10. Task 9 "creates the old row through `ensure_old_row` for the row it keeps" is incomplete: the event's FKs need rows for every `also_mutates` target (`event_edges.dst_artifact_id`, `schema.sql:118`) and, for `superseded_by`, the target (`artifact_link.dst_id`, `schema.sql:35`). Same for Task 10 `link`: both `src` and `dst` (`schema.sql:34-35`), not only the source.
11. Task 9 omits `apply_payload_to_frontmatter` → `write_field_to_frontmatter` (`event_create.rs:516`, `update.rs:1518-1588`): it takes the path from the ROW, holds the catalog lock across the file write and names an absolute path. `link` uses it too (`link.rs:223`). A path-based variant is needed.
12. Global Constraint "no catalog lock across a file write" (E4a-R20) is broken by the old arms Tasks 8 to 10 would reuse: the prose allocator writes the file inside the `IMMEDIATE` tx (`augmentation.rs:~2088-2104`), `event_create` writes the twin inside the tx and lock (`:603-691`), `link` the relation line (`link.rs:~237-262`). Each derived arm needs file-first-then-rows with its own restore; the outlines say "unchanged".
13. Task 10 `link` supersedes: the old arm's `artifact::upsert(&cat, &dst)` (`link.rs:303`) breaks R4 "never upsert"; the derived arm should use `refresh_old_row_if_present` for the dst.
14. Task 10 "`augment` and `update_entry`: `ensure_old_row` for the params row" is wrong for `update_entry` and for `append_entry`'s params path: both refuse without an AUGMENTATION row (`augmentation.rs:440-444`, `:866-871`), which `ensure_old_row` does not create. In a worktree the old arm copied the augmentation into the shadow (`worktree.rs:~257-273`); the derived arm forks nothing (R3), so a worktree `update_entry`, `augment merge` or params `append_entry` finds no augmentation. The plan needs an R13-style rule for these (main: existing augmentation or refuse; worktree: refuse naming the main checkout). Only `augment` replace (`create_or_replace_augmentation`) needs `ensure_old_row` (FK `schema.sql:137`).
15. Task 8 covers only the prose allocator. The params path (`augmentation::append_entry`, `augmentation.rs:844`) reads `params` ids from the catalog for `next` (`:~983-987`) and for adoption; `file_allocator::allocate(text, prefix)` cannot serve it. The outline does not say whether the params path stays on rows.
16. Task 8 "adoption re-specified by the file alone" is unspecified, and the obvious rule fails: a derived write raises the mark to `n` in the same file write (`dual_write.rs:~145-150`), so "recorded = mark ≥ n" adopts nothing, and a retry after a lost response writes a duplicate. The rule has to be "an identical section (title, body, cites as rendered) already in the file is this call's", which drops C1-R3's "recorded" distinction.
17. Task 8 cites: `resolve_cites` reads old rows (`resolve_cite_ref` `augmentation.rs:2550`, `grammar_form_of`) and writes `entry_cite` rows that need a slug (`:~2013-2029`). The outline says nothing about either on the derived arm.
18. Task 8 lock: `open_lock_file` and `holder_record_path` hardcode `write.lock` (`write_guard.rs:330-366`, `:202-204`); the helper needs a name parameter. `.codescout/ledger.lock` needs `.gitignore` rules plus `crates/*` twins (`.gitignore:84-85,137,142`; `tests/hook_config.rs:710`); other opted-in repositories will show it as untracked. Neither is in the outline's file list.
19. Task 8 worktree rule ("allocate in the session's checkout ... git reports a conflict"): git merges identical changes cleanly, so the two `entry_high_water_<P>: n` lines do not conflict when both sides wrote the same `n`, and two sections conflict only when inserted at the same anchor. UNVERIFIED by a run (git behaviour, reasoning only); a test should pin what happens before the refusal `append_entry.rs:100-129` is lifted.
20. Tests that pin the CURRENT door for `append_entry`/`event_create` under an open gate and must move to the writes-off leg: `doc_ref.rs:2185` (`a_write_by_a_derived_unique_key_is_refused_while_its_old_rows_are_two_none_or_gone`, actions list `:~2222-2226`) and `doc_ref.rs:2522-2569` (asserts `append_entry` → old id). Not in the outline.
21. `name_the_target` (`artifact.rs:243-310`, not `:243-255`) and `write_target_id` (`:204-221`): with an unresolved key both give no names (`artifact::get(key) = None`), so each derived arm must name its own result as `update::call_derived` does (`update.rs:~965-985`); the local `WriteTarget{id}` (`artifact.rs:198-202`) clashes by name with `write_target::WriteTarget`.
22. `augment` calls `event_create::call` directly with a hex id (`augment.rs:528`), bypassing the door; Task 9's derived arm must accept that path (hex through `resolve_for_write`) or the gate-check note changes behaviour. Not in the outline.
23. Doc surface missing from Task 13: `docs/manual/src/concepts/entry-citations.md` mentions `reserved_max` (grep hit), a field the derived arm drops.
24. Measured-seams line drift (minor): `write_guard.rs:393,463` are now test fns at `:391`, `:467`; `name_the_target` range above.

### Not verified

- Whether git reports a conflict for two worktree allocations of the same id (drift 19): reasoning, no run.
- Whether any opted-in reader reads `entry_cite` `origin='write'` rows (readers found by grep: `rekey.rs`, `gc.rs`, `graft.rs`, `link_scan/mod.rs`, `derived/old_catalog.rs`, `doctor/scope.rs`, `cutover/old_rows.rs`); not read.
- `merge_worktree` with derived worktree rows that carry no `worktree_fork` event: not read.
- Existence in this tree of `an_undeclared_anchor_refuses_by_name_and_writes_nothing`, `an_index_row_without_its_anchor_is_refused_and_names_the_missing_half`, `append_refuses_an_id_prefix_that_cannot_be_cited`: taken from the pre-E6a scout, not re-grepped.
- Lines marked `~` were counted inside ranges read, not grep-hit (e.g. `update_entry.rs:~76`, `augment.rs:~412-416`, `create.rs:~474-484`, `create.rs:~880-884`).

# Part B — doctor, indexer, skills, residuals (Tasks 11-13)

## Scout E6b-B: Tasks 11, 12, 13, E6a residuals, latency, merge exposure

Tree: `.worktrees/e6b-derived-writes-20261123`, HEAD `080908d9c`. All line numbers below were read in this session on that tree unless marked (main) or UNVERIFIED. Read-only; nothing written except this file.

### Task 11

#### Where the R12 checks run
- All row checks run inside `call()` under the catalog lock, after the derived read (`doctor.rs:1016 read_derived_checks`, lock at `:1021`).
- `scan_artifact_paths` (`doctor.rs:3005`, called `:1064`) reads `SELECT id, abs_path, file_sha256 FROM artifact ORDER BY abs_path` (`:3022`), the whole catalog, then per row: `abs_path_must_be_absolute` `:3037`, `backslash_in_abs_path` `:3052`, `ads_colon_in_abs_path` `:3057`, `dotdot_segment_in_abs_path` `:3062`, `missing_file` `:3067`, `row_behind_file` `:3076`, `frontmatter_id_is_not_a_catalog_id` / `frontmatter_id_mismatch` (one function, `check_frontmatter_id_matches_catalog`) `:3084`, `abs_path_outside_managed_roots` `:3090`. Every push is gated by `scope.admit(check, id, abs_path)` (row filter by scope, not by member).
- `scan_worktree_scoped` (`doctor.rs:3837`, called `:1075`; also `reseat_worktree` `:2676`) reads every row, keeps rows under a linked worktree (`:3851-3854`), emits `worktree_scoped_row` (`:3895-3900`).
- Other catalog-row scans in the same call: `scan_active_registrations_with_missing_root` `:1039`, `scan_commits_git_root` `:1074`, `scan_frontmatter_status_mismatches` `:1080`. The test constant `CATALOG_AND_NO_CATALOG_CHECKS` (`doctor/derived_tests.rs:969`) lists 24 checks that read the old catalog on every path plus 3 that read none; R12 names a subset.
- `scan_frontmatter_id_mismatches` (`:7005`) is called only from `run_fix` `repair_frontmatter_id` (`:2398`, `:2415`), not from the report.

#### How doctor decides a derived scope today
- `read_derived_checks` (`doctor/population.rs:714`): `derived_checkout(ctx)` `Ok(None)` gives `DerivedChecks::OldPath` (`:720-721`); otherwise `plan_members` (`:588`) reads each member's opt-in one at a time (`opt_in_state` `:573-579`, `guard::opted_in`): the session checkout, the main checkout of a worktree session, every linked worktree at `scope=repo`, and every umbrella member (from `doctor/scope.rs:618 umbrella_member_roots`; a member is a "report" checkout only at `scope=umbrella|all`).
- Opted-in members are read concurrently against one deadline (`population.rs:734-748`); each member is `Source::Derived`, `OldCatalog`, `Pending` or `Failed`; scans 25-44 take their documents per member via `doctor_scope.serve(docs, ..)` (`doctor.rs:1053`).

#### `not_run` mechanism: exists, key checks only
- `NotRun { check, reason, scope }` (`population.rs:484-488`); `scope` is the checkout name, never a path.
- Filled only for the two derived key checks (`Check::is_derived_path_only` = `DuplicateKey | InvalidKey`, `doctor.rs:207-209`) and only for a report member whose read was `Pending` or `Failed` (`population.rs:796-802`).
- `summary.not_run` is inserted only on a run that tried the derived path (`doctor.rs:1989-1991`); `summary.served` beside it (`:1994-1996`). The old path has neither.
- `by_check` keys: every `Check::ALL` except a derived-only check that did not run (`doctor.rs:1486-1490`), with `0` meaning "ran, found nothing". A row check reported `not_run` must also be dropped from `by_check` there; the filter today knows only `is_derived_path_only`.
- The row scans are catalog-wide and partitioned by `scope.admit`, not by member checkout. A per-checkout `not_run` (the NotRun shape) needs the row scans to skip rows under a stopped member's root while still running for an old-catalog member of the same scope.

#### Tests that pin doctor output on an opted-in checkout (will collide with Task 11)
- `doctor/derived_tests.rs:1003-1022 assert_the_catalog_checks_ran`: on an opted-in checkout whose index will not open it asserts every one of the 27 checks is a `by_check` key and `missing_file == 1` (callers `:1099`, `:1117`, `:1150`).
- `derived_tests.rs:1071-1095 assert_the_key_checks_did_not_run`: asserts `not_run` checks equal exactly `["duplicate_key", "invalid_key"]` (`:1078`).
- `derived_tests.rs:1199-1225 not_run_is_an_empty_list_on_a_derived_run_and_absent_on_the_old_path`: `not_run == []` on a derived run.
- `derived_tests.rs:16 summary_total_partitions_by_check_on_an_opted_in_repository`, `:353 doctor_by_check_carries_the_key_checks_with_zero_on_a_clean_opted_in_repository`, `:804 the_old_doctor_report_is_byte_identical_when_not_opted_in` (the "unchanged" half), `:95 an_old_path_doctor_report_keeps_its_by_check_key_set_and_row_bytes`, `:2121 the_guide_a_doctor_call_is_delivered_names_the_derived_report_the_code_gives` (guide text).
- `doctor/umbrella_tests.rs:391 doctor_umbrella_reports_a_pending_and_a_failed_member`, `:466 an_old_catalog_checkout_of_the_scope_is_in_served_and_not_in_not_run`, `:725 served_is_present_exactly_on_a_run_that_tried_the_derived_path`.
- `adapter.rs:2604`, `:2665`: compact-summary tests that render `summary.not_run`.

#### Fix paths on rows
- `run_fix` arms: `prune_missing` `:2294`, `reseat_worktree` `:2371`, `repair_frontmatter_id` `:2398`, `rehome` `:2472`, `export_augmentations` `:2547`. `prune_missing` removes rows only under a root that no longer exists (`validate_prune_request`, `:2051-2055` refuses a live root). It cannot remove one stale row under a live checkout.

### Task 12

- Old indexer, production: one call site, `tools/reindex.rs:489 indexer::index_repo_sync`, in the target loop `:487`; dispatched from `tools/librarian.rs:170`. Targets per scope (`reindex.rs:318-368`): `All` = workspace roots (or one named `repo`), `Repo` = `cp.git_root`, `Project` = `cp.abs_path`, `Umbrella` = the umbrella's member paths. Orphan sweep at `Scope::All` without `repo` (`:395-411`). Derived phase after the old one (`:849-884`), `reindex_derived::run` / `run_umbrella` (`reindex_derived.rs:507`).
- `librarian/mod.rs` reindex: now `reindex_cli` at `mod.rs:743`, its `indexer::index_repo` call at `:872`; the function is `#[cfg(test)]` (`mod.rs:742`). Not a production path.
- Linked-worktree skip: `indexer.rs:397` (`is_linked_worktree(abs_root)` gives `report.skipped` with the reason, `:398-403`); test `indexer.rs:5302`.
- Other row writers that the "indexer stop" does not cover: `CatalogFrontmatterSyncer::sync_frontmatter` (`adapter.rs:90`, updates an existing row's status), `gc::maybe_reconcile` (`adapter.rs:528`), `create` (below), `refresh_old_row_if_present` (`old_row.rs:43`).
- `scope::derived_members` exists: `scope.rs:437-446`. Returns `Ok(None)` unless `ctx.derived == DerivedSource::Checkout` and a current project exists; else `members_of(ws, cp, scope)` (`scope.rs:340`): `Members { checkouts: Vec<Member{git_root, prefixes}>, not_opted_in: Vec<String>, no_git: Vec<String> }` (`scope.rs:310-327`). At `Umbrella|All` it maps each member of **the session's one umbrella** (`umbrella_of`, `scope.rs:159-179`, keyed by `cp.umbrella`) to its git root; a worktree session reads its own checkout for its main checkout's member (`:381-385`). An opt-in that git cannot read for any member is `?`: the whole call refuses (`scope.rs:395-416`, `member_opted_in`).
- Umbrella representation: `WorkspaceConfig.umbrellas: Vec<Umbrella { name, members: Vec<PathBuf> }>` (`workspace.rs:16-17`, `:32-36`); a member is any path (a subdirectory is allowed). `CurrentProject.umbrella: Option<String>` is the **first** umbrella whose members contain the project (`current_project.rs:33`, `:46`, `:90-96`), project-local `.codescout/workspace.toml` umbrellas before the global ones (`:104-110`). Nothing lists "every umbrella containing a checkout".
- `create`'s old row: `create.rs:735 artifact::upsert_and_mint_slug`, `:736 finalize_in_tx` (`:534`; `ensure_registration` `:577`), second call `:764` (`write_new` `:590`).
- R14 refusals today on a document with no old row:
  - By key (`move`, `rekey_prefix`, `gather`; all in `key_fields`, `doc_ref.rs:61-67`): the door resolves through `resolve_one` (`doc_ref.rs:241`) → `document_id_of` (`catalog/cite_text.rs:188`), refusal `"no catalogued document of this repository has the key `{key}`; if the file exists, run librarian(action=\"reindex\") and retry, or pass its 16-hex id"` (`cite_text.rs:283-286`; remedy const `:303`). The gone-file write refusal also names reindex (`:271-276`).
  - By hex: `move` → `"unknown id `<id>`"` (`mv.rs:406-408`); `graft` (hex only, not in `key_fields`) → `"unknown from_id ..."` / `"unknown into_id ..."` (`graft.rs:52-55`, also `catalog/graft.rs:142,147`); `gather` (`refresh::call`) → `"no augmentation for artifact '<id>' — call doc(action=\"augment\") first"` (`refresh.rs:38-41`); `rekey_prefix` → no refusal found: `rekey_prefix_rows` reads `own_path` optional and skips the prefix check when absent (`catalog/rekey.rs:686-700`), and the per-artifact body step returns `Ok(())` when there is no row (`rekey.rs:406-414`) (end-to-end outcome UNVERIFIED: `preflight_write_through` at `:708` not read).
- `status`: no scope parameter; it reports reindex progress rows (`status.rs:1-3`, `call` `:45-47`) and, for the session's checkout only, its derived sidecar rows (`derived_rows`, `status.rs:61-82`). It has no umbrella answer at all.
- `find` at `umbrella|all`: answers from derived when every member opted in (`find.rs:1003-1013`, via `derived_members`); a semantic call only when `derived_vectors` and an embedder are attached (`find.rs:1001-1002`); otherwise the old catalog, naming the members.
- Reindex-naming remedies that become false once a checkout stops: files with `action=\"reindex\"` text in `src/`: `catalog/cite_text.rs` 3, `tools/doc_ref.rs` 5, `tools/doctor.rs` 3, `tools/find.rs` 7, `tools/find_semantic_derived.rs` 4, `tools/get.rs` 1, `tools/state_at.rs` 2, `tools/delete.rs` 2, `tools/mod.rs` 1 (`refuse_without_old_row`, `:243-244`, used by `legibility_scan/mod.rs:459`, `audit_doc_refs/mod.rs:1153`), `cli/boxes/end.rs` 4 (old-arm `CATALOG_STEP` `:653`, `CATALOG_UNREADABLE` `:659`), `cli/backfill_chunks.rs` 1, `memory/intent/boxes.rs` 1, `memory/intent/decisions.rs` 1, `tools/semantic/index.rs` 1 (counts from `grep -c`; tests included).

### Task 13

claude-plugins (`/home/marius/work/claude/claude-plugins/codescout-companion/skills/`), read only:
- `reconnaissance/SKILL.md`: `:91` (no hand allocation, no pre-written row), `:94-98` the `append_entry` call, `:101` "records the high-water mark", index row in the same write, `:103` anchor, `:105` "sole id allocator", `:121` count after the call lands.
- `reconnaissance/references/append-entry-anchoring.md`: `:17-20` "section, the high-water mark and the Index row land together" (cites `augmentation.rs:1796`), `:36-43` (`augmentation.rs:1481-1486, 1221-1224, 1524-1537`), `:47` (`:1454-1477`), `:65-69` "no id was allocated", "the reservation `INSERT` sits in an `IMMEDIATE` transaction" (`augmentation.rs:1802-1812`), `:73-78` (`append_entry.rs:180-195, 150-160`), `:88-93` sole allocator / reserve-only call. The `entry_reservation` INSERT claim is what R9 removes on the derived arm. Cited line numbers not re-checked (UNVERIFIED; the old scout called them stale).
- `reconnaissance/references/reconnaissance-patterns-template.md`: `:7` "after reindex", `:80-98` the `append_entry` recipe and "Do not reserve a row", `:149`.
- `reconnaissance/references/patterns-tracker.md`: `:20` "Search the catalog", `:37` "reserves its prefix", `:44-45` "after `reindex`", "avoids waiting for reindex", `:68` `librarian(action="reindex")` before a baseline.
- `tracker-hygiene/SKILL.md`: `:18` librarian catalog as Observed; `:20` `link`, `augment` named; `:37-65` catalog precondition gate (`:56` doctor `augmentation_declared_but_absent`, `:58` link_scan, `:65` already reads `summary.not_run`); `:103` repair step 1 `librarian(action="reindex")`; `:108-114`; `:123` `augment`/`append_entry`/`update_entry`; `:181` `doctor` `missing_file` filtered to this project; `:197` D4 "`librarian(action=\"reindex\")` for orphans"; `:219` supersedes via `link`; `:397-409` `doc(move)` / `link` / "the reindex cascade-drops"; `:413-432` sweep entry via `update` with `extra`, and `append_entry` for HY; `:448-464` degradation. `references/tracker-hygiene-log-template.md:143-147` the HY `append_entry` recipe.
- `spec-drift/SKILL.md`: `:17-21` find/get by catalog (`kind=spec`), `:68` the `event_create` verdict call, `:71` "Read back with `doc(action="event_list", id=..., kinds=["verdict"])` to confirm it landed". On a derived checkout `event_list` reads the file's event sections (`timeline.rs:32-35`), and per R10 a verdict on an unflagged spec is a row only, so this read-back finds nothing there.
- `spec-drift/spec-drift.test.sh`: `:2-3` comment names `event_create`; `:24` needles `event_create`, `"verdict"`, `outcome`, `"gate"` (shape only; no row or event_list check); `:35` zero criteria.

codescout:
- `docs/TAXONOMY.md`: `:26`, `:97`, Main table `append_entry` recipes `:120-138` (hex artifact ids in rows, e.g. `:122`, `:124`, `:131`), `:197-198` "— one call, from the main checkout", `:217-220` entry_collection vs prose, `:489`.
- Recipe-check tests, `src/librarian/tools/append_entry.rs` `mod taxonomy_recipes` (`:3078`): `every_taxonomy_append_entry_recipe_is_one_the_code_accepts` `:3728`, `every_sidecar_prompt_append_entry_call_is_one_the_code_accepts` `:4486`, `every_ledger_append_entry_recipe_is_one_the_code_accepts` `:5107`, `every_work_stream_taxonomy_recipe_is_one_the_code_accepts` `:6049`, scanner tests `:3850`, `:4118`, `:4154`, `:4170`, `:4613`, `:4678`, `:5525`, `:5623`, `:5769`, `:5790`, `:6106`, `:6309`, `:6327`. They mirror the old allocator's refusal texts verbatim: `"allocate_entry_id: `{}` does not declare an entry_prefix"` (`:3374`, `:4433`, `:5057`) and `"... is not declared by this ledger"` (`:3389`, `:4446`, `:5070`), and say the check "Mirrors `allocate_entry_id`" (`:3353`).

### E6a residuals

Ledger `progress.md:68` (final review M-1..M-7). Note `progress.md:58` holds a second, different M-1..M-7 list (Task 5 minors).

| # | Residual | Code now | Natural E6b task |
|---|---|---|---|
| M-1 | Arm decided twice per call | door `doc_ref.rs:124-130`, verbs `update.rs:586`, `delete.rs:65`; box door `cli/boxes/door.rs:85` + `lifecycle_anchors.rs:63`; MCP `tools/memory/intent.rs:333` (+`:499`) + `adapter.rs:544-553` | Tasks 7-10 (each verb joining `DERIVED_WRITE_ACTIONS`, `doc_ref.rs:55`, adds one more pair; settle the pattern in Task 7) |
| M-2 | Batched-box refusal: absolute paths, untrue reason | `tools/memory/intent.rs:485-510` (text `:508`), `memory/intent/boxes.rs:101-108` doc | none (ruled acceptable; text pass in Task 13 if wanted) |
| M-3 | `Tool::derived_writes_open` on the core trait | `tools/core/types.rs:1737`, override `adapter.rs:544` | none |
| M-4 | `refresh_old_row_if_present` takes a whole `WriteTarget` | `old_row.rs:43` | Task 7 (same file gets `ensure_old_row`) |
| M-5 | "writes exactly as before" tests check less than named | `update_derived_tests.rs:623`, `delete_derived_tests.rs:728` | Tasks 7-10 (each adds its own such test; fix the shape once) |
| M-6 | MCP box route reads the gate on every call, reads included | `AdapterDoor::new`, `tools/memory/intent.rs:332-341` | none (or Task 14 measurement) |
| M-7 | `derived_writes_open` returns a `Result` that is never `Err` | `tools/mod.rs:217-232` | Task 7 (first new caller) |
| — | Derived `delete` of a hex id whose file is gone refuses | `write_target.rs:110` → `refuse_unless_regular_file` `:174-177` ("the file `rel` is deleted in this checkout's working tree") when the index still holds the document; delete hint `delete.rs:427-435` names `librarian(action="reindex")` as the remedy | Task 12 (its remedy dies with the indexer stop; `prune_missing` cannot help, `doctor.rs:2051-2055`) and Task 11 (`missing_file` goes `not_run`, so doctor stops showing such rows) |
| — | Derived `box end` does not follow typed events across a move | `cli/boxes/end.rs:279-288 catalog_ask`, `:574-576 TYPED_EVENTS_STEP`, `derived_answer` `:587-637`; graft refuses a missing `into_id` `graft.rs:55` | Task 7 (`ensure_old_row` can create the `into_id` row; the ledger ruling says the graft step returns then) |

Also open from the [[test-escape-hardening:I-2]] fix wave (`progress.md:70`, `:72`): a vector-only orphan after a failed vector delete has no remedy (`delete.rs:438-446`): none.

### Latency

Data file `docs/research/data/2026-11-23-e6a-derived-writes.txt`: CLI process per call, no resident server; derived p50 213.5 ms vs old 73.5 ms; the first call of each block (index current after an untimed `find`) was 114.6-116.8 ms, the nine after it 209-223 ms.

Cost centres on the derived `update` path (`update.rs:586` → `call_derived` `:847`):
1. `read_fresh` per call (`write_target.rs:93`) → `open_fresh` (`derived/reader.rs:81`): git open + HEAD (`:117-118`), guard checks (`:119-121`), seed check (`:123`), schema open (`:132`), and `is_current`, which runs `layer_matches` (`derived/worktree.rs:357-385`): a `git status` walk (`changed_markdown`, `repo.statuses` `:159-161`) and a re-read and re-hash of every changed markdown file, on every call, even when current.
2. After the previous call's own edit the index is not current, so `open_fresh` runs `refresh_at` / `update_with_working_tree` (`reader.rs:139-151`, `worktree.rs:402`). This is the likely ~100 ms step between the first and later calls of a block (the data file says "cause not profiled"). In a server, every write makes the next derived call refresh.
3. The opt-in read twice per call: the door `doc_ref.rs:126` and the verb `update.rs:586` each call `derived_writes_open` → `derived_checkout` → `guard::opted_in` (`guard.rs:30`): `Repository::open`, `head()`, `peel_to_tree`, read the `.gitignore` blob (`guard.rs:59-80`). (M-1.)
4. `written_names(.., false)` (`update.rs:968`) → `key_holders_in_checkout` (`lifecycle/scan.rs:181`, "Two git processes"). The old arm on an opted-in checkout pays this too (`update.rs:773-774`), so it is not part of the difference, but on the derived arm the index just read already holds the key's holders (`query::documents_with_key`).
5. `refresh_old_row_if_present` (`old_row.rs:43-81`) re-reads the written file and runs `derive_metadata`: one file read plus one `UPDATE`; small.

### Merge exposure

`080908d9c` is an ancestor of `experiments` and is the merge base; `experiments` merged it at `b4059ab74` with its own side (parents `7dc1575bc`, `080908d9c`). `git diff --stat 080908d9c experiments -- <paths>` lists 49 files (+7551/-2918). Since that merge only `b6a756136` touched these paths (`cli/boxes/read.rs`, `librarian/lifecycle/listing.rs` new, `lifecycle/mod.rs`, `memory/intent/boxes.rs`). A 3-way merge of E6b into experiments sees every one of the 49 as changed on the other side.

Files E6b Tasks 7-12 would touch that experiments changed since `080908d9c`:
- Task 7: `tools/create.rs` (117; `3e64b8eac` changes the failed-catalog-commit text, `400fbfd98`), `catalog/artifact.rs` (5; `d6e706424`).
- Task 8: `tools/append_entry.rs` (48; `6c3aa4b86` recipe-gate finding, `595199368`), `catalog/augmentation.rs` (20). Not changed: `catalog/dual_write.rs`, `cli/write_lock.rs`, `agent/write_guard.rs`.
- Task 10 / box side: `memory/intent/boxes.rs` (447), `memory/intent/decisions.rs` (247), `cli/boxes/write.rs` (4882, split into the new `cli/boxes/write/rewrite.rs` 1849 by `e4909a365`), `cli/boxes/promote.rs`, `record.rs`, `flush.rs`, `pending.rs`, `read.rs`, `core.rs`, `batch.rs`, `commit.rs`, `open.rs`, `root.rs`, `timeline.rs`, `check.rs`, `mod.rs` (E6a's worktree sites sit in several of these).
- Task 11: `tools/doctor.rs` (135; `018f1ce31` prune_missing with root becomes a dry run until confirm, `a44d54602` export_augmentations, `5ceb6bfa3`). `doctor/population.rs` unchanged.
- Task 12: `indexer.rs` (88; `d6e706424`: a vanished row kept by a reindex is stamped missing and gives up its key, which is the behaviour the `delete.rs:431` hint describes), `librarian/mod.rs` (15), `tools/find.rs` (89; `09bd67b53` `hints.dropped_after_page`), `tools/status.rs` (2), `tools/artifact.rs` (2).
- Unchanged on experiments: `tools/reindex.rs`, `tools/scope.rs`, `tools/doc_ref.rs`, `catalog/cite_text.rs`, `tools/write_target.rs`, `tools/old_row.rs`, `tools/update.rs`, `tools/delete.rs`, `tools/event_create.rs`, `tools/link*.rs`, `tools/augment.rs`, `tools/graft.rs`, `tools/mv.rs`, `tools/rekey_prefix.rs`.

### Plan drift

1. Plan: the old indexer has two call sites, `reindex.rs:489` and `librarian/mod.rs:844`. Code: `mod.rs:872` sits in `reindex_cli`, which is `#[cfg(test)]` (`mod.rs:742-743`); the only production call is `reindex.rs:489` (dispatch `librarian.rs:170`).
2. Plan (Task 12): "`scope::derived_members` over each umbrella". Code: `derived_members` (`scope.rs:437`) covers only the session's one umbrella (`cp.umbrella`, first match, `current_project.rs:90-96`), returns `None` for a non-`Checkout` context, and refuses the whole call when one member's opt-in cannot be read (`scope.rs:395-416`). A "every umbrella containing this checkout" helper must be written; reindex targets at `scope=all` are workspace roots, not checkouts (`reindex.rs:320-331`).
3. Plan (Task 12): "`status` and `find` at umbrella scope answer from derived". Code: `status` has no scope and no umbrella answer (`status.rs:45-82`); only `find` does (`find.rs:1003-1013`). The "status sees only the session checkout" residual is about `derived_rows` (`status.rs:61`).
4. Plan (Task 7 vs R11 / Task 12): Task 7's derived `create` stores a row "only when `art.augment` is set"; R11 says `create`'s row writes stop only together with the indexer stop, when every member of every umbrella has opted in. Code: `create` always writes a row today (`create.rs:735-736`). As written, Task 7 would stop rows for an opted-in member of a mixed umbrella before Task 12's predicate exists.
5. Plan (Task 11 before Task 12): Task 11 reports `not_run` "on a derived checkout whose rows are no longer maintained"; that predicate is Task 12's stop rule, which does not exist yet. Code: doctor's only per-member state is opt-in / read success (`enum OptIn`, `population.rs:524`; `opt_in_state` `:573`).
6. Plan (R12): the checks are `frontmatter_id_*`, `row_behind_file`, `missing_file`, `abs_path_*`, `worktree_scoped_row`. Code: two checks are named `abs_path_*`; three more (`backslash_in_abs_path`, `ads_colon_in_abs_path`, `dotdot_segment_in_abs_path`) run in the same row loop (`doctor.rs:3052-3066`), and `frontmatter_status_mismatch`, `backslash_in_git_root` and others also read rows (`derived_tests.rs:969-981`). The list needs to be stated exactly.
7. Plan (Task 11): "`summary.not_run` names them". Code: `NotRun` is per checkout (`population.rs:484-488`), but the row scans are catalog-wide and filtered by `scope.admit`, not by member (`doctor.rs:3022-3048`). Per-checkout `not_run` needs a member partition of the row scans. Three existing tests pin the opposite (`derived_tests.rs:1003-1022`, `:1078`, `:1199-1214`).
8. Plan (R14, Task 12): `move`, `rekey_prefix`, `gather`, `graft` on a document with no row "refuse naming the plain reason". Code: by key the refusal names `reindex` (`cite_text.rs:283-286`, `:303`); by hex `move` says "unknown id" (`mv.rs:407`), `graft` "unknown from_id/into_id" (`graft.rs:52-55`), `gather` tells the caller to `augment` (`refresh.rs:38-41`), and `rekey_prefix` appears not to refuse at all (`rekey.rs:686-700`, `:406-414`).
9. Ledger (Task 3 ruling): a row left by a failed derived delete stays "until `doctor --fix prune_missing` or a closed gate". Code: `prune_missing` refuses a root that exists (`doctor.rs:2051-2055`); the `delete.rs:431` hint's remedy is `librarian(action="reindex")`, which Task 12 removes for a stopped checkout. After Task 12 only the rollback switch remains.
10. Plan (Task 13): spec-drift `:68-71` and `spec-drift.test.sh:24`. Code: the test checks needles only (`:24`); the real break is `SKILL.md:71`, whose `event_list` read-back cannot see a row-only verdict on a derived checkout (`timeline.rs:32-35`, R10).
11. Plan (Task 13): TAXONOMY recipes. Code: `TAXONOMY.md:198` says "one call, from the main checkout", which R9 (allocate in the session's checkout) contradicts; the recipe-check tests mirror `allocate_entry_id`'s refusal texts verbatim (`append_entry.rs:3374`, `:3389`, `:4433`, `:4446`, `:5057`, `:5070`), so Task 8's allocator must keep those texts or Task 13 must change the mirrors.
12. Plan (Measured seams): reindex-naming remedies are refused only on the derived arm. Code: at least `refuse_without_old_row` (`tools/mod.rs:243-244`), `find.rs` hints, `cite_text.rs:303`, `delete.rs:431` keep naming reindex for an opted-in checkout; after Task 12 each is false for a stopped checkout.
13. Plan (E6b intro): E6b builds on `080908d9c`. Code: experiments differs from it in 49 files under the scoped paths, including `create.rs`, `doctor.rs`, `indexer.rs`, `append_entry.rs`, `augmentation.rs`, `boxes.rs`, `decisions.rs`, and `cli/boxes/write.rs` (split into `write/rewrite.rs`). Merging experiments into the E6b branch before Task 7 avoids rewriting against stale text.

### Not verified

- `rekey_prefix` on a hex id with no row: whether `preflight_write_through` (`rekey.rs:708`) refuses, and what the call returns.
- Whether the post-edit refresh rewrites every table or only the edited document (`refresh::refresh`, not read); the ~100 ms attribution in Latency item 2 is inferred from the data file's first-call/next-call split, not profiled.
- How many times `guard::opted_in` runs per CLI `doc update` in total (`derived_checkout_for_result` not read).
- The path by which a hex id of a working-tree-deleted document reaches `refuse_unless_regular_file` (via `resolve_for_read`, not read); the refusal site is read.
- The line numbers that `append-entry-anchoring.md` cites in codescout's `augmentation.rs` and `append_entry.rs`.
- Whether `scan_frontmatter_status_mismatches`, `scan_commits_git_root` and `scan_active_registrations_with_missing_root` should join R12's `not_run` list (they read rows; plan silent).
