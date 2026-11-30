# E8-1 scout report (read-only, 2026-11-30, branch experiments)

Method: codescout symbols/grep/read_file; counts of tests came from one read-only python
regex pass (heuristic: a test "touches the old catalog" when its body mentions
`artifact::get(`, `events::`, `links::`, `entry_cite::`, `augmentation::get`, `row_id_at`,
`old_row::`, `.catalog.lock()`, `cat.conn`, `query_row`, `FROM events|artifact|...`). It
includes seeding, so treat the counts as an upper bound ("refs", not "asserts").

## HEADLINE (details below)

1. `augment` is NOT "drop a row": the old `augmentation` row IS its state (augment.rs:218-247,
   :362-402). The sidecar write-through only republishes an ALREADY-declared, already-existing
   sidecar and never creates one (augmentation_sidecar.rs:421-424 doc, :453-455 `!path.is_file()`
   returns default). A derived `augmentation` table exists but is derived FROM sidecars
   (derived/schema.rs:198-207, query.rs:538 `augmentation_of`). Removing the row with no
   decision means `doc(augment)` stores nothing. Needs an operator ruling (see Decisions).
2. `event_create`: the old catalog holds the only record of events whose text twin is skipped
   (kind with no twin, or document read by a program): event_create_derived.rs:36-38,
   :154-163 ("the event is still recorded", R10). Dropping the row drops those events.
   Also: default parent (`events::latest_for_artifact`, :138-143), the verdict intent check
   (`refuse_unresolvable_intent`, event_create.rs:368-401, reads `events`/`event_edges` BY GLOBAL
   EVENT ID), `observe` (note -> observation row, event_create.rs:539-556).
3. `delete` JSON is built from old-row facts: `old_catalog_row`, `cascades`, `recoverable`,
   `vectors_deleted` (delete.rs:188-216, :247-251), and `call_gone` (the stale-row repair, whole
   verb, delete.rs:277-337) has no meaning without a row. `resolve_for_delete` also reads the
   old catalog for hex ids (write_target.rs:278-283).
4. `append_entry`: the `slug:local` arm only matches legacy params entries (params writes are
   refused since E7b-2: augment.rs:272-276), `slug` is a catalog-minted value with NO derived
   equivalent. `entry_cite` rows (record_rows, append_entry_derived.rs:360-391) are old-only;
   the `**Cites:**` text line is what the derived `edge` table reads.
5. Production callers OUTSIDE the delete list exist for several items (section B), notably
   `derived/build.rs:83,1031` imports `indexer::first_h1`, `doctor/population.rs`,
   `reindex.rs`, `tools/mod.rs::tracker_row` (called by `audit_doc_refs/mod.rs:1173`),
   `lifecycle_anchors.rs:151`, `edit_markdown.rs:1689` -> `librarian_sync`.
6. Two more write paths outside the seven touch the old row: `lifecycle_anchors.rs:151`
   (refresh) and `audit_doc_refs` via `tracker_row` (ensure_old_row, tools/mod.rs:233-241).
7. Failure mode today: file write can already be done when the catalog half fails
   (update/link/event/append undo or leave disk ahead); create removes its file; delete has
   already removed the file. Details in section 5 per writer.

## Shared mechanics (read once)

- `old_rows_maintained` (row_upkeep.rs:26-58): false only when the checkout and every umbrella
  member opted in. Only create.rs:780, tools/mod.rs:233, reindex.rs:572, doctor/population.rs:748
  consult it in production. The other six writers ignore it: they write rows unconditionally.
- `ensure_old_row` (old_row.rs:236-275): row at path -> refresh + attach sidecar; else
  `guard_temp_workspace_write(&cat.conn)` (temp_write_guard.rs:62, a guard for the SHARED catalog),
  `insert_new` (hash-of-path id), `ensure_slug`, attach sidecar. Refusal `id_held_elsewhere`
  (old_row.rs:287-316) if another path's row holds the id. Id of an inserted row =
  `artifact_id_from_abs(abs_path)` (old_row.rs:129-131).
- `refresh_old_row_at` (old_row.rs:181-201): one UPDATE of status/title/owners/tags/sha/mtime.
- `old_id_for` / `old_ids` (doc_ref.rs:497-502, :478-490) read the catalog ONLY in a
  linked-worktree session (`chosen_rows_under`); otherwise `artifact_id_from_abs(root/rel)`.
  So `WriteTarget.old_id` (write_target.rs:49-54) = path hash in a main checkout, = worktree row
  id if one exists in a worktree session. This feeds the `id`/`artifact_id` fields many writers return.
- `Catalog` open sets `busy_timeout = 5000` (catalog/mod.rs:639). `ctx.catalog` is a parking_lot
  Mutex (`ctx.catalog.lock()` blocks without timeout in-process; never `try_lock`).

---

## 1. create (src/librarian/tools/create.rs)

Q1 What the sites do. `write_new_derived` (create.rs:763-840):
- :780 `writes_row = augment.is_some() || old_rows_maintained(ctx, git_root)` (no lock).
- :782 `write_new_utf8` (file FIRST, no-clobber).
- :802-806 if writes_row: `OldRowFacts::read` then `ctx.catalog.lock()` + `record_created_row`.
  else: id = `artifact_id_from_abs(full)` (:811).
- `record_created_row` (:847-871): `ensure_old_row` (own tx), then tx `finalize_in_tx`
  (:565-596: upserts the augmentation row when `augment` was given, params "{}"), on failure
  `artifact::delete_inserted`.
- Failure after publish: `commit_failed` (:734-750) removes the file and made dirs (:822-830).
Q2 Observable behaviour from the old-catalog sites:
- `id` field of the answer (:834 `out.insert("id", id)`): row id vs path hash. Equal for a new
  file except a stale row at that path (ensure_old_row keeps ITS id, old_row.rs:245-252).
- Refusals from `ensure_old_row`: `id_held_elsewhere` (old_row.rs:310-315), temp-workspace guard
  (old_row.rs:257-261), `OldRowFacts::read` read-door refusal (old_row.rs:93-99). All lead to
  file removal (:822-830).
- `augment` on create: the augmentation row (create.rs:574-590). This is state, not an
  observation: see headline 1. No derived writer for it exists.
- Everything else: old row only.
Q3 Replacement: rowless branch already exists (create.rs:811 `artifact_id_from_abs(full)`):
  delete `writes_row`, `record_created_row`, `finalize_in_tx`, the `commit_failed`/dir cleanup
  tail for the catalog (keep file-write refusals :783-797). `augment` arm: none exists (decision).
  `refuse_taken_prefixes_in_index` (:873-897) is already derived.
Q4 Tests: create.rs inline: 62 tests, 19 touch the catalog; create_derived_tests.rs: 30/6;
  create_lifecycle_tests.rs: 57/6; link_dir_tests (augment/reindex) separate. Most load-bearing:
  `a_derived_create_refused_inside_ensure_old_row_removes_its_file` (create_derived_tests),
  `assert_failed_catalog_finalization_is_atomic` (create.rs:962-1071, trigger-injected failure,
  file removal), `a_derived_create_with_augment_writes_the_augmentation` (create_derived_tests).
  `a_stopped_checkout_create_never_reaches_ensure_old_row` already pins the rowless path.
Q5 Failure: catalog locked/busy -> row write errors after 5 s busy timeout, file REMOVED, create
  refuses naming rel_path (create.rs:812-830). Never loses a file write silently. Catalog absent:
  runtime is not built at all (see A/E8 roadmap: `try_build_runtime_with` None).

## 2. update (src/librarian/tools/update.rs)

Q1 `call_derived` (update.rs:~611-700):
- :632 `row_id_at(&cat, abs_path)` (lookup before anything).
- :634-654 `catalog_only_fields` (entry-prefix claim in `extra`, :583-596): worktree session ->
  `refuse_catalog_only_in_worktree` (:639); no row -> refusal "cannot apply ... old catalog holds
  no record" (:644-651).
- :666-675 holds the catalog lock and passes `CatalogProbe{cat,id}` into `prepare_file_edit`
  (:843). The probe is used at :888 and :980 (`refuse_taken_prefixes_of` ->
  `augmentation::refuse_taken_prefixes_shown(&cat.conn...)` :821-836) and at :1012, :1079
  (`augmentation_of(probe)`: append_mode prepends `## <date>` section and `history_cap` trims,
  :1012-1020; shrink guard allows trim when append_mode+history_cap, :1077-1082).
- :677-684 file write (`write_catalogued_file`), then :685 `refresh_old_row_if_present`
  (error mapped to `file_written_but_catalog_failed_naming`).
Q2 Observable:
- Prefix-claim refusals: no row -> refusal text (:644); worktree refusal (:639); taken-prefix
  refusal against OLD owners (:888, :980).
- Body behaviour: append_mode/history_cap from the OLD augmentation row changes the written body
  (:1012-1020) and the shrink guard (:1079). Observable file content.
- `refresh_old_row_if_present`: old row only, but its failure is an observable error after the
  file is written (:685).
Q3 Replacements (all exist):
- prefix check: `create::refuse_taken_prefixes_in_index(project, declaring, prefixes)`
  (create.rs:873-897, derived, async, over `derived::query::documents`).
- augmentation shape: `derived::query::augmentation_of(conn, rel_path)` (query.rs:538, returns
  prompt/entry_collection/params_schema/append_mode/history_cap from the sidecar). Needs a
  `Fresh` read in `call_derived` (the resolver's `fresh` is available via `resolve_for_write`
  only if the handle is returned; NOT CHECKED whether `WriteTarget` carries one - it carries
  `row: DocumentRow`, write_target.rs:47-48, not the connection).
- row_id/refresh/worktree refusal: delete. Drop `refuse_catalog_only_in_worktree` use here (the
  prefix claim then works in worktrees too: decision).
Q4 Tests: update.rs inline 90 tests, 26 touch catalog (upper bound); update_derived_tests.rs 16/0;
  lifecycle_update_tests 39/0. Most load-bearing: `a_real_catalog_failure_after_the_file_write_
  leaves_disk_ahead_of_the_catalog` (dies with the site), the append_mode tests (NOT CHECKED
  names) and the two `archiving_a_*_bug_*_is_refused_and_writes_nothing` (they read catalog refs
  but assert refusals).
Q5 Failure: file is written BEFORE the row refresh; a locked/busy catalog -> refresh errors after
  5 s, update reports the error but the file edit STANDS (disk ahead of catalog,
  update.rs:685-686). No hang beyond busy_timeout (+ mutex wait).

## 3. delete (src/librarian/tools/delete.rs)

Q1 Sites: dry run :185-189 `row_id_at` + `cascades_of` (:78-110, counts augmentation, links in/out,
  observations, events, entry_cite out + unrebuildable); real delete: file removed first (:221-226),
  then :227-240 `row_id_at` + `artifact::delete` (FK cascade), then :246-256 vectors via
  `ctx.artifact_store.delete(id)` (Qdrant has no FKs). `call_gone` (:277-337): `row_id_at` at
  :288 and :316, dry run cascades, `artifact::delete`, vectors; refuses "nothing to delete" when
  no row (:283-286).
Q2 Observable (all in the answer): `old_catalog_row` (:208), `cascades` (:209), `recoverable`
  sentence incl. "augmentation, events, links and observations are catalog-only and not
  recoverable" (:113-121, :193-205), `vectors_deleted` (:251), `deleted` in call_gone
  (`existed`, :333). Errors `file_deleted_but_row_kept` (:340-376),
  `file_and_row_deleted_but_vectors_kept` (:378+). `call_gone` is itself the observable verb
  for `DeleteResolution::Gone` (write_target.rs:231-243, :255-307).
Q3 Replacement: file removal + guards (:144-161) stay. Delete dry-run cascade facts: derived
  equivalent for "what is lost" would be edges to/from (`query::edges_from`/`edges_to`,
  query.rs:424, :448) and `events_of` (query.rs:327) - both exist but report text-derived facts
  that the file deletion loses by definition; or drop the `cascades` key. DECISION. `call_gone`:
  derived index knows a deleted file (`query::deleted_with_key`, query.rs:214) but there is no
  old row to drop: ruling needed (refuse "already gone", or `deleted:false` no-op).
  Derived vectors of the deleted file: NOT CHECKED (derived refresh presumably drops chunks).
Q4 Tests: delete.rs inline 16 tests, 5 touch catalog; delete_derived_tests.rs 19/1 (but 19
  matches of `artifact_store`: the vector-delete tests). Most load-bearing:
  `delete_preview_names_the_outgoing_entry_citations_the_cascade_destroys` (10 refs),
  `delete_removes_the_old_row_and_its_cascade_at_the_same_path`,
  `a_derived_delete_whose_catalog_delete_fails_says_delete_again`.
Q5 Failure: file removed BEFORE catalog; catalog failure -> error says file is gone and how to
  retry (delete.rs:340-376); a vector delete failure leaves orphan vectors with no retry path
  (:378-392 doc). Locked catalog: waits 5 s, then error. File deletion is never lost.

## 4. augment (src/librarian/tools/augment.rs)

Q1 Sites: `call_derived` (:262-308): worktree -> `refuse_catalog_only_in_worktree` (:262-267);
  replace: `row_id_at` + `augmentation::get` for kept params (:272-281) and prompt-required refusal
  (:270); `OldRowFacts::read` (:284); `ensure_old_row` (:285-286) which also attaches a declared
  sidecar's augmentation; merge with none -> `refuse_without_augmentation` (:287-292). `apply`
  (:311-390): `preflight_write_through(&cat, id)` (:316-317), merge branch upserts the row
  (:342-358) then `sidecar_write_through` (:370-376), replace branch `create_or_replace_
  augmentation` (:152-198: `artifact::get`, `augmentation::get`, `upsert`, write-through).
Q2 Observable: ALL of it. The returned value is `"ok"` plus `name_answer` (:297-302). The state
  written is the augmentation row (prompt, params_schema, append_mode, history_cap). Refusals:
  prompt required, initial-params-violate-schema (:121-130), merge-without-augmentation (:287),
  worktree (:262), sidecar refusals (preflight :316-317, write_through :61-100 texts say "the
  catalog row now disagrees..."). Sidecar file write is the only non-row side effect
  (:370-376, publishes only when the sidecar is already declared AND exists:
  augmentation_sidecar.rs:300-314, :453-455).
Q3 Replacement: NONE exists. Derived readers exist (`query::augmentation_of`, query.rs:538);
  derived writer does not. Existing pieces: `augmentation_sidecar::{render, write,
  declaration_stamped}` (augmentation_sidecar.rs:353-382) which can create a sidecar file and
  stamp `expects_augmentation:` into the frontmatter (`declaration_stamped`, :361-369; today
  only `doctor fix=export_augmentations` does that). So a derived `augment` = write the sidecar
  (create if undeclared; stamp the declaration; republish if declared) and let the index
  derive. That is a NEW behaviour (augment would start committing files:
  augmentation_sidecar.rs:421-424 says it deliberately must not). Params/entry_collection are
  already refused (augment.rs:269-276). DECISION for the operator.
Q4 Tests: augment.rs inline 7 tests, 3 touch catalog; augment_derived_tests.rs 10/1;
  link_dir_tests.rs has 8 `doc_augment_*` tests asserting `augmentation::get` after refusals
  (:369-373, :409, :461, :815). Most load-bearing:
  `doc_augment_refuses_a_sidecar_dir_link_recoverably_before_its_shape_is_stored`,
  `a_refusal_from_write_through_stays_recoverable_and_keeps_its_own_remedy` (augment.rs),
  `a_merge_refuses_to_republish_a_shape_field_it_did_not_set` (augment.rs).
Q5 Failure: the row is upserted before the sidecar write; sidecar failure -> message "WAS
  updated ... NOT written" (:61-100). Locked catalog: lock held across the whole of `apply`
  (no await); busy -> error after 5 s, nothing partial.

## 5. event_create_derived (src/librarian/tools/event_create_derived.rs)

Q1 Order (file header :19-34, code :88-193): resolve over index -> refusals -> `preflight_twin`
  -> :321 `ensure_rows` (`ensure_old_row` for the doc and every `also_mutates` / `superseded_by`
  target, :306-336) -> :138-143 lock: `refuse_unresolvable_intent` (verdict only) and default
  parent `events::latest_for_artifact` -> :152-163 file writes (field write + text twin;
  `twin()` can SKIP, :255-266) -> :183-193 `OldRowFacts::read` then :187 lock:
  `record_in_one_transaction` (:403-415: `refresh_old_row_at` then `EventRecord::insert`:
  source, `supersedes` link, event row, edges) and `observe` (note text -> observation row).
Q2 Observable:
- `parent_event_id` in the answer (event_create.rs:560-569): default from the old catalog's
  latest event for the artifact (:141-143). With the twin: derived `event` table holds the same
  events once indexed.
- Refusals: intent check texts "target event .. not found / is kind=.., not intent / already
  resolved" (event_create.rs:380-401), global by event id; `id_held_elsewhere`, temp guard.
- Events NOT recorded anywhere but the old catalog: kind with no twin, document read by a
  program (`twin()` Skipped, :255-266; answer `text_twin: "skipped: ..."`). Dropping the row =
  such events vanish. Observable: later `get`/state_at/timemachine reads.
- `observe` (note -> observation): old row only (but readers of observations are E8-2).
- Supersedes link / event edges / source: old rows only.
Q3 Replacement: default parent: `derived::query::events_of(conn, rel_path, None, None, None, 1)`
  (query.rs:327, newest first). Intent check by global event id: NONE exists; derived has
  `events_of` (by document) and `event_resolved_by(conn, rel, event_id)` (query.rs:362, same
  document only). Intent in another document would become unresolvable (behaviour narrowing).
  `ensure_rows`, `record_in_one_transaction`, `observe`, `OldRowFacts::read`: delete. Skipped
  twins: ruling needed (refuse such events, or keep recording to nowhere).
Q4 Tests: event_create_derived_tests.rs 43 tests, 13 touch the catalog; event_create.rs 3/0.
  Most load-bearing: `a_superseded_by_target_with_no_row_gets_a_row_and_a_supersedes_link`,
  `a_note_on_a_single_writer_document_writes_the_twin_in_the_session_checkout`,
  `a_worktree_event_rows_each_document_it_names_at_the_worktree_path_and_forks_none`.
Q5 Failure: rows ensured BEFORE the files; a failure in step 5 -> `undone` restores every file
  written (:420-455) and the ensured rows stay. A busy catalog fails at step 2 before any file
  (nothing lost) or step 5 after files (files restored). No hang beyond 5 s.

## 6. link_derived (src/librarian/tools/link_derived.rs)

Q1 Order: resolve -> refusals (no text home, rel not label, destination no `[[key]]`) -> files
  (superseding dst `status: superseded` via `write_field_to_file` :108-116; source relation line
  :118-134) -> :194-203 `record`: `OldRowFacts::read` x2, lock :197, `ensure_old_row` x2 (:198-199),
  tx `links::insert_with` (:202-204), best-effort `events::insert` superseded_by (:205-207).
Q2 Observable: `src_id`/`dst_id` returned in `superseded.id` and `name_answer` (:136-165) = row id
  (path hash in a main checkout; worktree row id in a worktree). Refusals from `ensure_old_row`
  (`id_held_elsewhere`, temp guard). Edge + superseded_by event: old rows only. The text twin
  line already carries the edge for the derived `edge` table.
Q3 Replacement: ids = `target.old_id` (write_target.rs:54; already computed per target; the
  `WriteTarget` of both ends exists in `call`) - `record` collapses to nothing. Delete `record`,
  `link_row`, `superseded_by_event` (link.rs, NOT CHECKED whether used elsewhere).
Q4 Tests: link_derived_tests.rs 32/5; link_write_tests.rs 9/4; link_dir_tests.rs 56/21 (mixed
  scopes). Most load-bearing: `a_supersedes_link_writes_the_dst_status_then_refreshes_its_row_and_
  never_upserts`, `a_worktree_link_rows_each_end_at_the_worktree_path_and_forks_none`,
  `link_by_keys_with_no_rows_writes_the_line_and_rows_both_ends`.
Q5 Failure: files first, then rows; row failure -> `undone` puts the source back, destination
  status write stays and the error says so (:96-99, :127-129). Busy catalog: 5 s then error.

## 7. append_entry_derived (src/librarian/tools/append_entry_derived.rs)

Q1 Sites: :104-108 `resolve_cite` second form (`raw.contains(':')`): lock, `resolve_cite_ref
  (&cat.conn, raw)`, `grammar_form_of(&cat.conn, git_root, &dst_ref)`. :214 file write
  `write_ledger` (no lock). :217-218 `record_rows(ctx, target, token, refs)` (:360-391): no cites ->
  `refresh_old_row_if_present`; cites -> `OldRowFacts::read`, lock, `ensure_old_row`, tx
  `ensure_slug` + `entry_cite::insert_with` (origin "write") per ref. Failure -> `undone`
  restores the ledger (:396-410). Path cite also calls `old_id_for` (:121, reads catalog in a
  worktree session).
Q2 Observable: answer `cites` = grammar forms (:239-241), unaffected by rows. `dst_ref` feeds ONLY
  `entry_cite` (old only). Observable from the old catalog: (a) the `slug:local` form resolves
  only against old params entries (augmentation.rs:560-580); error text "append_entry: cite `..`
  - no such entry (slug or local id not found)" (augmentation.rs:582-584); (b) `grammar_form_of`
  refusals for that form (cite_text.rs:58-130) judged over OLD rows (`population_of(conn..)`,
  cite_text.rs:~105); (c) refusal `ensure_old_row` family; (d) `record_rows` error after file write.
Q3 Replacement: for the hex and path forms derived already: `cite_by_id` (:167-186) and the third
  form (:112-127) resolve over `fresh`; `index_form` (:190-205) renders `[[key]]`. `dst_ref` and
  `record_rows` and `refresh_old_row_if_present` delete. `old_id_for` in the path form -> delete
  with `dst_ref`. For `slug:local`: see A.
Q4 Tests: append_entry_derived_tests.rs 31 tests, 5 touch the catalog; append_entry.rs inline 108/1.
  Most load-bearing: `an_append_with_a_cite_in_a_worktree_rows_the_ledger_at_the_worktree_path`
  (8 refs), `a_failed_row_write_restores_the_ledger`, `a_hex_cite_of_a_document_the_index_holds_
  renders_its_key`.
Q5 Failure: file written, then rows; row failure -> ledger put back (`undone`), refusal stays
  recoverable. Busy: 5 s then restore. No lost write.

---

## A. `slug:local` resolution

`resolve_cite_ref(conn, raw)` (catalog/augmentation.rs:544-612) tries: (1) 16-hex id exists in
`artifact`; (2) `<slug>:<local>`: `artifact.slug` joined to `artifact_augmentation`, takes its
`entry_collection`, reads `params` JSON and checks `params[collection][].id == local`
(:566-596), else the "no such entry" error (:597-600); (3) path suffix over `artifact.abs_path`,
byte-exact, 0 -> `cite_did_not_resolve`, >1 -> `cite_is_ambiguous` (:609-620). In
append_entry_derived only arm (2) still calls it (:104-108); arms 1 and 3 are already derived.
`grammar_form_of(conn, root, dst_ref)` (cite_text.rs:58-) turns the result into `[[key]]` or
`[[key:TOKEN]]` after checking key space, key duplicates (over OLD rows, `population_of`), repo name.

Derived equivalent: NONE EXISTS as a function. Pieces: derived `entry(rel_path, token, ...)` table
(derived/schema.rs:115-122; only a test helper `testkit::entry_tokens` testkit.rs:436 and
refresh.rs:306 read it; no production `query::` fn), `query::documents_with_key` (query.rs:78),
`query::document_at` (query.rs:68), `index_form` (append_entry_derived.rs:190-205) for the
`[[key]]` half. The slug has NO derived equivalent: it is a catalog-minted column
(`artifact::ensure_slug`, old_row.rs:268). The arm only works for legacy params entries, and
params writes are refused since E7b-2 (augment.rs:272-276, update path), so after E8-1 arm (2) can
only be (i) deleted (a `slug:local` cite then falls to the path arm and refuses
`did not resolve`) or (ii) re-expressed as `key:TOKEN` over `entry` rows (a new production
query fn `entry_exists(conn, rel_path, token)` would be needed; NOT part of the roadmap).
Recommend (i) unless an operator wants `key:TOKEN` cites by hand.

## B. Delete-list items with a production caller OUTSIDE the delete list

(Non-test only; "list" = items named in the roadmap E8-1 row.)

- `ensure_old_row`: callers = create.rs:853 (writer), event_create_derived.rs:323, link_derived.rs:198-199,
  augment.rs:285, append_entry_derived.rs:372 (writers) and OUTSIDE: `tools/mod.rs:241`
  (`tracker_row`, called by `audit_doc_refs/mod.rs:1173`). audit_doc_refs writes a tracker's
  augmentation params in the old catalog ("the scan reads and writes the tracker's augmentation",
  mod.rs:205-213): an eighth writer, NOT CHECKED beyond that line.
- `refresh_old_row_if_present`: update.rs:685, append_entry_derived.rs:367 (writers) and OUTSIDE:
  `lifecycle_anchors.rs:151`. `refresh_old_row_at`: event_create_derived.rs:412, old_row.rs:247.
- `old_rows_maintained`: create.rs:780, and OUTSIDE: `tools/mod.rs:233`, `reindex.rs:572`,
  `doctor/population.rs:748`; `ROWS_NOT_MAINTAINED` at `reindex.rs:575`, `doctor/population.rs:794`.
  (tests: cli/boxes/door.rs:583, audit_doc_refs/mod.rs:2742, testfixture.rs:357, update.rs:1333.)
- `row_upkeep.rs` items: same as above (only two items: `old_rows_maintained`, `ROWS_NOT_MAINTAINED`).
- `old_row.rs` other items: `row_id_at` used by delete.rs:186/228/288/316, update.rs:632,
  augment.rs:274 (writers); `attach_declared_augmentation` also `reindex.rs:194`
  (OUTSIDE, restore_declared_augmentations); `refuse_catalog_only_in_worktree` augment.rs:261,
  update.rs:639; `refuse_without_augmentation` augment.rs:287; `OldRowFacts::read` also
  `testfixture.rs:131`, `doc_ref.rs:852` (tests).
- `indexer.rs`: OUTSIDE callers = `derived/build.rs:83,1031` (`first_h1`, production, derive_metadata
  - MUST MOVE before deleting), `librarian/mod.rs:834-845` (`reindex_cli`; its own callers:
  only tests found, :903-1186; NOT CHECKED whether a CLI dispatches it by another name),
  `artifact_store.rs:524,538` (`write_embeddings_v2`, `delete_chunk_vectors`; on the list),
  `cli/backfill_chunks.rs:21,99`(on the list), `tools/reindex.rs:615,883` (old phase, on the list).
  `read_force_include` (indexer.rs:966) is private; config/project.rs:214 and catalog/chunk.rs:67
  mention it in comments only.
- `backfill-chunks` CLI: `src/main.rs:411` (Commands variant) and `:839` (dispatch), `src/cli/mod.rs:13`
  (all of the CLI's own wiring, delete together); `tools/reindex.rs:1141` and its test :3978
  mention the command in a refusal note (OUTSIDE; reword); `indexer.rs:1500-1508,1815` messages.
- `artifact_store.rs`: OUTSIDE production users = `librarian/mod.rs:496-565` (build) and :792-845
  (`reindex_cli`), `tools/mod.rs:118` (the `ToolContext.artifact_store` field, E8-4 per roadmap but
  the field's builder and `derive_ctx` copy `adapter.rs:670` must go together), `delete.rs:246,323`
  (writer), `doctor.rs:775` (`scan_retired_vector_collections`), `catalog/find.rs` (27 refs, old
  semantic find: a reader, E8-2/E8-5), `tools/reindex.rs:650,670`.
- `catalog_frontmatter_sync`: `adapter.rs:50-126` (impl) and :128-131 (`install_catalog_frontmatter_
  sync`), re-export `librarian/mod.rs:5`, `server.rs:449` (call), and the hook's trigger
  `util/librarian_sync.rs:49` + `tools/markdown/edit_markdown.rs:1689` (`sync_after_frontmatter_
  write`): all inside the hook's own chain, none outside it; tests `tests/edit_markdown_catalog_
  sync.rs` (NOT CHECKED content) and adapter.rs:3483-3573.
- `derived_vectors` coupling: `librarian/mod.rs:559-571`: `derived_vectors: artifact_store_present.
  then(|| Arc::new(ProductionDerivedVectors))`. The comment says nothing is opened or connected at
  boot (mod.rs:566-567); making it unconditional `Some(...)` looks safe but NOT CHECKED:
  `for_checkout` backend resolution and the `ArtifactBackend` default when Qdrant is down
  (derived_vectors.rs, NOT READ). `ArtifactBackend::resolve` is in `derived_vectors` (mod.rs:497).

## C. Proposed split of E8-1

Order: riskiest behaviour change first, deletion after, each green by itself.

E8-1a  Decisions + writers drop their row (behaviour change).
  Files: tools/create.rs, update.rs, delete.rs, augment.rs, event_create_derived.rs,
  event_create.rs (intent check, EventRecord), link_derived.rs, link.rs,
  append_entry_derived.rs, lifecycle_anchors.rs (refresh), tools/mod.rs (`tracker_row` +
  audit_doc_refs/mod.rs:1173 call), write_target.rs (`resolve_for_delete` hex arm / `Gone`),
  and the tests of those files (rewrite the 5-26 catalog-touching tests per writer: replace with
  file and derived-index asserts; delete the tests that pin old rows: old_row.rs tests are
  deleted in 1c). Reason first: it is the only slice that changes what callers see; every later
  slice then deletes code with no live caller. Sub-order inside: easy rowless ones first (create,
  link, append_entry, update, lifecycle_anchors), then delete (dry run JSON), then event_create
  (twin-skipped events), then augment (needs the sidecar decision; if undecided split it out as
  its own slice and leave `ensure_old_row` alive for it).
  Gate for 1a: `old_rows_maintained` has no production caller from writers; `ensure_old_row` has
  only `augment.rs` (if deferred) and `tracker_row`.

E8-1b  Startup decoupling and vector stores (no write-path change).
  Files: librarian/mod.rs (`build_tool_context_with`: `derived_vectors` unconditional, or tied to
  the derived backend only), `librarian/derived_vectors.rs`, `tools/doctor.rs:775`
  (`scan_retired_vector_collections` reads `ctx.artifact_store`; decide: delete the retired-collection
  scan or re-source it from derived vectors), `delete.rs` vector delete (already removed in 1a),
  `adapter.rs:670` `derive_ctx`. Reason: after 1a no writer needs `artifact_store`; this slice makes
  derived vectors independent of Qdrant availability. Do it BEFORE deleting `artifact_store.rs`
  so `ToolContext.artifact_store` is `None`-able in production first. Keep the field (E8-4).

E8-1c  Pure deletion of the dead code.
  Delete: `old_row.rs`, `row_upkeep.rs` (move `ROWS_NOT_MAINTAINED` users: `reindex.rs:572-575`,
  `doctor/population.rs:748,794` - they go with the old reindex phase and doctor's row-upkeep
  checks; if doctor is E8-2, keep a stub const until then and say so), `indexer.rs` (first MOVE
  `first_h1` out: it is used by `derived/build.rs:83,1031`), `artifact_store.rs`,
  `cli/backfill_chunks.rs` (+ `main.rs:411,839`, `cli/mod.rs:13`, reword `reindex.rs:1141`),
  the old reindex phase in `tools/reindex.rs` (:615-900), `reindex_cli` (`librarian/mod.rs:710-850`
  and tests :903-1196), `adapter.rs:50-131` + `server.rs:449` + `util/librarian_sync.rs` +
  `edit_markdown.rs:1689` (catalog_frontmatter_sync) + `tests/edit_markdown_catalog_sync.rs`.
  Reason: dead only after 1a/1b; the compiler proves it. Split 1c in two if size matters:
  1c-i hook + CLI + `reindex_cli` (small), 1c-ii `indexer.rs` + `artifact_store.rs` + old phase
  (large; `catalog/find.rs` uses `artifact_store` 27x and `indexer::embed_queue_items` in tests,
  so find/chunk tests must be dropped or rewired in the same commit, NOT CHECKED).

Not in any slice by the roadmap but forced by the above: `audit_doc_refs` (tracker_row), `reindex.rs`
`restore_declared_augmentations` (:194), `doctor/population.rs`. Decide whether they ride 1a/1c
or wait for E8-2/E8-3.

## Decisions the plan needs from the operator (found by this scout)

D1 `augment`: after the row goes, does it (a) write/create the committed sidecar and stamp
   `expects_augmentation:` (new file-writing behaviour; contradicts augmentation_sidecar.rs:421-424
   "never creates"), or (b) stay on the old row until E8-5 and be refused where no sidecar is
   declared, or (c) be retired? Also `create(augment=...)`.
D2 `event_create` events with a skipped twin (no twin kind / program-read document): refuse them,
   or accept that they are recorded nowhere?
D3 `delete`: keep the `cascades`/`old_catalog_row`/`recoverable` keys (from edges and events of the
   index) or drop them; `Gone` with no row: refuse or no-op.
D4 `slug:local` cites: delete the arm (recommended) or port to `key:TOKEN`.
D5 Verdict intent check across documents: narrow to the same document.

## NOT CHECKED

- `audit_doc_refs/mod.rs` write path beyond `tracker_row` (line 1173).
- `derived_vectors.rs` and `for_checkout` backend resolution; whether derived vectors tolerate a
  missing Qdrant.
- Content of `tests/edit_markdown_catalog_sync.rs`, `tests/cli_doc.rs` (27 catalog refs),
  `tests/server_installs_librarian_hooks.rs` (26) and other `tests/` integration files for
  old-catalog asserts after these verbs (counts above are grep matches of `catalog|artifact::get|
  old_row`, not per-verb).
- Whether `link::link_row` / `superseded_by_event` / `EventRecord` have other callers.
- Whether `reindex_cli` is dispatched by anything but tests.
- Exact names of the append_mode tests in update.rs.
- Whether `WriteTarget` can carry a `Fresh` for `query::augmentation_of` in `update`.
