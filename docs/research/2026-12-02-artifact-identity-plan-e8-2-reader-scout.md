# E8-2 scout: the live readers drop the old catalog

Read-only scout, `experiments` at `2c8324c1d` (index was 1 commit behind; every line below was read
with `read_file`/`symbols` in this session unless marked **not re-read**). "Floor" = a name-matched
count that can miss tests whose name does not match.

Inputs read: roadmap (whole file), memo paragraph "STATE 2026-12-01 (E8-1c)", E8-1c plan lines 1-60.

## 0. Headline findings (read these first)

1. **H1(a) breaks the box verbs unless E8-2 also changes `entry_handle`.** `memory/intent/boxes.rs:931-938`
   `entry_handle(by_key, abs)` returns the file stem only in a linked worktree
   (`names_entries_by_key`, :924-926); everywhere else it returns `artifact_id_from_abs(abs)`, a 16-hex
   id, and passes it to `doc get`/`doc update`: `box_set_with_tags` (boxes.rs:1353, :1370),
   `rewrite_entry` (:1889, :1943), `open_box` (:967-974), `locate_entry` (:2031), decisions
   `resolve_olds` (decisions.rs:225-229) and `door.set_anchors(&at.id, ..)` (decisions.rs:633). Today
   those hex ids resolve without the catalog through `read_by_hex`'s no-row branch (doc_ref.rs:363-381:
   `old_ids.id_for(rel)` = hash of path). Refusing every hex id makes `box edit/now/close/reaffirm/
   supersede` fail in every main checkout. Fix: `entry_handle` always returns the key (the worktree
   branch already proves the key path works).
2. **H1(a) makes keyless and shared-key documents unaddressable.** `classify` refuses paths
   (doc_ref.rs:176-188: "Paths are not accepted"); write_target.rs:19-20 says a keyless document is
   named "only by its hex id and its rel_path". After H1(a) a document whose file name gives no key
   (`invalid_key`) or whose key is shared (`duplicate_key`) has no input form at all. The plan must
   state the remedy in the refusal (rename the file) — agent-visible.
3. **The typed `RefusalKind` does not cross the door.** `bridge_recoverable_error` (adapter.rs:1166-1174)
   rebuilds `crate::tools::RecoverableError` from `message`+`hint` only and drops `kind`; the box door
   calls it (cli/boxes/door.rs:68, :93). So "reword `without_a_catalog_row` with the typed RefusalKind"
   needs the kind carried through the bridge (or the door to downcast before bridging).
4. **Outputs still hand out the 16-hex `id` that H1(a) will refuse on input**: `create` always answers
   `id` (create.rs:707-710), `name_answer` inserts `id` (write_target.rs:76-90), `get` head `id`
   (get_derived.rs:166-167), `delete` answers `id` for a keyless doc (delete.rs:170-173), find items
   (find.rs:745-760 via `DocNames`), doctor violations `artifact_id`. The roadmap does not say whether
   E8-2 drops `id` from answers. Decision needed (IRON LAW 1/2: an id the server refuses should not be
   offered).
5. **The `append_entry` cite path no longer reads the catalog** (see §1 "append_entry" and §7).
6. Two live old-catalog touches no E8 slice names: `gc::maybe_reconcile(&lib_ctx.catalog, ..)` on every
   librarian call (adapter.rs:370-380), and reindex's `temp_write_guard`/`delete_orphan_repos`/
   `backfill_commits` (reindex.rs:249-299). E8-1c D5 said "E8-2 and E8-3 own" the last two.

## 1. Non-test production sites outside `catalog/` and `cutover/` that read the old catalog

### get (observations, augmentation, commits/freshness) — `src/librarian/tools/get.rs`
- :354-402 one `ctx.catalog.lock()` block: `observations::list_for_artifact(&cat, &id)` (:358-371,
  only when `include_observations`), `augmentation::get(&cat, &id)` (:373),
  `catalog::commits::head_commit(&cat, gr)` (:381-385), `catalog::commits::topo_distance(&cat, gr, rc, hd)`
  (:388-399). Used: `out["observations"]` (:407-409), freshness `topo_distance_from_head` (:420-428),
  `provenance.commits_behind_head` and `head_commit` (:440-449), `augmentation` merge (:513-540: derived
  sidecar shape + old `created_at`/`updated_at`; old row alone when no sidecar).
- `get_derived.rs:255-257` `old_ids(ctx, project)` for links (reads catalog only in a worktree session).
- Schema: `include_observations` (artifact.rs:275); CLI `--include-observations` (cli/doc.rs:271-272, :316-317).
- `commits` table: get is the **only** live reader. `state_at` sets `topo_distance_from_head: None`
  (state_at.rs:313, :467). Only writer: `backfill_commits` (reindex.rs:25-70, called :282-297).

### find `augmented` filter + catalog summary — `src/librarian/tools/find.rs`, `find_derived.rs`
- find.rs:497-530 `augmentation::list_all_ids(&cat)` builds an `id in/nin` filter;
  :662-675 `page.catalog_summary(&cat)` (find_derived.rs:113-127, `augmentation::list_all_ids` again);
  :729-730 `augmentation::get_batch(&cat, &row_ids)` feeds `item["entry_collection"]` (:775-777);
  :1045-1069 hints `augmented_present_but_out_of_scope` / `augmented_zero_is_catalog_wide`;
  :956-957 response key `catalog`. `catalog_degraded` is gone (grep: 0 matches) — confirms the memo.

### tracker_design — `src/librarian/tools/tracker_design.rs:497-522`
- `augmentation::list_all_ids(&cat)` then `artifact::get(&cat, id)` per id, keeps `kind=="tracker"`,
  emits `existing_trackers` `{id,title,kind}` and `existing_trackers_total`. Overflow hint (:539-542)
  names the dead tool `artifact_find`.

### audit_doc_refs / link_scan old ids
- `audit_doc_refs/mod.rs:579-590` `live_artifact_ids`: `SELECT id FROM artifact` (machine-wide).
- `audit_doc_refs/mod.rs:595-600` `rel_paths_of_ids(&Catalog, roots, ids)`; caller `name_legacy_ids`
  (:902-930) locks the catalog at :923.
- `link_scan/derived_report.rs:101-122` `report`: `old_ids`, `live_artifact_ids(ctx)`,
  `ctx.catalog.clone()`; :219-226 `rel_paths_of_ids(&old.catalog.lock(), ..)`. (Not named in the
  roadmap row; same functions.)
- `audit_doc_refs/resolver.rs:143` hashes the file's own path (no catalog) — stays.

### status — `src/librarian/tools/status.rs:87-99`
- `reindex_progress::read_all(&cat.conn)`. No production writer of the old-catalog progress table is
  left: `reindex_progress::publish` has only test callers (status.rs:206, :311); the derived phase
  publishes into the sidecar (`reindex_derived.rs:288-290`, `publish_in(.., Table::Sidecar, ..)`).
  The note text says "No reindex is publishing progress in this catalog" (status.rs:139-144).

### preview/memory — `src/librarian/preview/memory.rs:13-43`
- `observations::list_for_artifact(&cat, &row.id)` → `observation_count`, `latest_observations`.
  Carries `// cap-class: RESULT_CAP preview.observation_text — probed` (:10) for `OBSERVATION_TEXT_MAX`.
- No production writer of `observations` exists (grep `observations::insert`: tests only).

### doctor — `src/librarian/tools/doctor.rs` (prod lines 1-7663; 21,205 lines total)
- Fix modes (run_fix :1988-2282): `prune_missing` (:1996), `repair_frontmatter_id` (:2076), `rehome`
  (:2150), `mint_slugs` (:2179), `export_augmentations` (:2225, kept by R2). So **four** go, not five.
  Schema enum + text: librarian.rs:122-125 (`fix`, `root`, `old_root`, `new_root`), :130 (`confirm`
  names prune_missing/rehome). CLI: cli/doctor.rs:38-53.
- Row-upkeep checks (`Check::is_row_upkeep`, :187-201) — exactly ten: abs_path_must_be_absolute,
  backslash_in_abs_path, ads_colon_in_abs_path, dotdot_segment_in_abs_path,
  abs_path_outside_managed_roots, missing_file, row_behind_file, frontmatter_id_mismatch,
  frontmatter_id_is_not_a_catalog_id, frontmatter_status_mismatch. Sources: `scan_artifact_paths`
  (:2506-2624, `SELECT id, abs_path, file_sha256 FROM artifact`), `scan_frontmatter_status_mismatches`
  (:3515, :3519), `scan_frontmatter_id_mismatches` (:5266-5279, feeds the fix). Gate:
  `population.rs:748` `old_rows_maintained` → `stopped`/`ROWS_NOT_MAINTAINED` not_run (:765-771).
  Doctor `offset`/`limit` page `abs_path_outside_managed_roots` (librarian.rs:118, :127).
- Catalog-only checks (direct SQL on the old catalog, not through `DocSource`):
  `retired_object_still_present` (`scan_retired_objects` :684-740, sqlite_master/schema_version, called
  :1009); `backslash_in_git_root` (`scan_commits_git_root` :3132-3159, commits); 
  `augmentation_declared_but_absent` + `augmentation_declaration_unparseable`
  (`scan_augmentation_declared_but_absent` :5622-5755, LEFT JOIN artifact_augmentation);
  `sidecar_shape_drift` + `sidecar_unparseable` (`scan_sidecar_shape_drift` :5800-5938). That is six
  check names in four scans. Also `known_workspace_roots` (:2653-2688, commits) feeding the outside
  check, and `scan_terminal_status_with_caveat`'s `query_row` on `artifact` (:5523-5524).
- DocSource half: 16 scans call `scope.documents(conn, SQL, keep)` (:3679, 4101, 4187, 4304, 4465,
  4595, 4716, 4884, 5174, 5421, 6391, 6567, 6758, 7070, 7378, 7483). `DocSource::documents`
  (population.rs:221-266) runs the SQL on the old catalog, drops rows of `Derived` members and **keeps
  old rows of every other checkout** (nested checkout, other repository). R3 removes that SQL half.
- `DoctorScope::new` (scope.rs:185-263) → `cross_root_cites(conn, roots)` (:670-…) reads `artifact`,
  `artifact_link`, `entry_cite` for `cited_from_here`; the derived equivalent already exists
  (`DocSource::cross_root_cites`, used by `serve`, scope.rs:270-279).
- catalog_health (:1106-1170, :1529-1664): catalog-only keys `hidden_rows` (gc), `slug_coverage`,
  `move_candidates(_detail)` (gc::detect_move_candidates), `outside_roots_*` (row-upkeep), `audit`
  (E8-3). Not catalog: `declared_roots`, `unregistered_worktree_dirs`, `archived_fix_shas`,
  `open_bug_source_citations`, `entry_validity_scoped_by_project`, `cited_prefix_scoped_by_project`,
  `cross_root_cites_edges`, `hint`. So the block cannot be deleted whole; its name is a JSON key.
  A second cap-class annotation lives here: `doctor.outside_roots_display` (:1574).
- `entry_indegree` (:3656, `SELECT abs_path, status FROM artifact`) has test callers only (10 tests
  :16521-17189); production uses `entry_indegree_of` (DocSource).

### the hex door
- `doc_ref.rs:346-440` `read_by_hex`: `artifact::get(&cat, &id)` (:358-361), else matches every
  index document's old id (:363-381), else `scope_of` the row path (:386-394) with `RefusalKind`
  refusals (:384, :403, :415, :426, :430).
- `doc_ref.rs:476-491` `old_ids`: `chosen_rows_under(&cat.conn, &project.git_root)` in a worktree
  session (:478-482); 21 uses (symbols overview).
- `write_target.rs:244-271` `resolve_for_delete` `Input::Hex` arm: `artifact::get` + `scope_of`.
- `delete.rs:209-258` `call_gone` (writer, EXEMPT): `row_id_at`, `cascades_of` (:80-115), `artifact::delete`.
- `artifact.rs:492` `ctx.catalog.lock().set_audit_verb` and `librarian.rs:15` (audit, E8-3).

### append_entry key question (open)
- `append_entry_derived.rs` names no catalog (it is a non-exempt WRITER of
  `writers_boundary_tests.rs:10-21`). `resolve_cite` (:77-100): 16-hex → `cite_by_id`
  (:139-155, through `resolve_for_read`, i.e. `read_by_hex`); else a path / unique path suffix; "A key
  is not a cite form" (:102-106). `<slug>:<local>` finds no document and is refused
  (test `a_slug_local_cite_is_refused_as_unresolved`, append_entry_derived_tests.rs:614-636).
  After H1(a) the only cite form left is a path.

### row_upkeep.rs
- `old_rows_maintained` (:26-55) reads no catalog (pure opt-in logic); one production caller,
  `doctor/population.rs:748`. 8 tests in the file; ~25 test call sites elsewhere use it as a
  precondition (create/link/event/append/write_result/door/audit_doc_refs/lifecycle_anchors/update tests).

### bundled/file-provenance.py
- Done in E8-1: `key_index` (:566-580) reads `checkout_markdown_paths` + `document_key`, no database.
  `catalog_live_paths` no longer exists (grep). `catalog_paths` (:136-155) still opens
  `~/.local/share/librarian/catalog.db` read-only for 16-hex ids and swallows failure; its docstring
  says a hex id stays UNKNOWN once the file is gone (:137-139). `catalog_targets` (:461-492) tries
  `catalog_paths()` then `key_target`. Nothing to do in E8-2 beyond, optionally, the docstring.

### other readers in the area (not in the E8-2 row)
- `adapter.rs:370-380` `gc::maybe_reconcile` on every librarian call (writes/reads catalog_meta).
- `reindex.rs:249-258` temp guard on `cat.conn`; :260-277 `delete_orphan_repos`; :278-297
  `backfill_commits`; :349-366 audit export (E8-3).
- `memory/intent/decisions.rs:633-648` and `boxes.rs:1951-1964` dead branches (see §3).

## 2. What the derived index offers instead

| Group | Derived replacement (symbol) | If none: agent-visible effect |
|---|---|---|
| get observations | none (no writer since E8-1; no table) | `include_observations` returns nothing; accept-and-ignore (IRON LAW 6) or drop from schema (lowers budget) |
| get augmentation | `query::augmentation_of` (query.rs:538-557) already used (`Derived.augmentation`) | `augmentation.created_at/updated_at` disappear; a doc with only an old-catalog augmentation (no sidecar) reads `augmentation: null` (R2 export covers it) |
| get commits/freshness | none in the index; git directly: `derived/reader.rs:164 head_commit(repo)` (private), git2 `graph_ahead_behind`/revwalk | if dropped: `provenance.commits_behind_head`/`head_commit` gone and freshness never `stale` by distance. If ported to git: `backfill_commits` loses its last reader and can go (bug `2026-12-02-reindex-at-scope-project-backfills-no-commit-history-from-a` goes with it) |
| find `augmented` | `query::augmentation_shapes` (query.rs:561-575, rel_path → prompt) — filter on `rel_path`, not old `id`; per-item `entry_collection` from `augmentation_of` | `augmented_in_catalog` hint → count of the checkout's sidecars; `augmented_zero_is_catalog_wide` text is false today ("Augmentation lives only in the catalog DB", find.rs:1062) |
| find cold `catalog` summary | `counts.total`, `by_kind` already derived; `augmented` from `augmentation_shapes` | key name `catalog` stays or is renamed (contract) |
| tracker_design | `query::documents` (query.rs:97, `kind`) + `augmentation_shapes` | `existing_trackers[].id` → `key`/`rel_path`; trackers without a sidecar now listed or not (decide) |
| audit_doc_refs / link_scan live ids | `OldIds::for_root(root).id_for(rel)` over `query::documents` (hash of the checkout's own paths) | machine-wide set → this checkout only; or: classify every 16-hex citation as `legacy_id` with no live/dead split (ADR 2026-11-23 "dead artifact-id citation is refused at commit time on the machine that minted the id" must be re-read before choosing) |
| status | `derived::vectors::read_progress` already (status.rs:61-85) | old rows gone; 5 status tests re-point to the sidecar |
| preview/memory | none | `observation_count`/`latest_observations` leave the memory preview |
| doctor row-upkeep (10) | none (they check an old row against its file) | the ten checks and `fix=repair_frontmatter_id` vanish; `not_run`/`ROWS_NOT_MAINTAINED` machinery and `row_upkeep.rs` go |
| doctor augmentation checks | derived `problem` kinds `augmentation_unparseable`, `sidecar_missing`, `sidecar_invalid` (build.rs:1385, :1399, :1413, :1419) — `key_violations` ignores them (population.rs:893 `_ => {}`) | map to `augmentation_declaration_unparseable`, `augmentation_declared_but_absent`, `sidecar_unparseable` or rename; `sidecar_shape_drift` has no meaning without an old row → drop |
| doctor `backslash_in_git_root`, `retired_object_still_present`, gc health, slug_coverage, move_candidates, prune/rehome/mint_slugs | none | drop (R3) |
| doctor DocSource SQL half, `DoctorScope::new` cross_root_cites | members' derived docs; `DocSource::cross_root_cites` | rows of non-member checkouts no longer checked (R3 accepts) |
| hex door | H1(a): `classify` keeps detecting `Input::Hex` (doc_ref.rs:136-138) and refuses | see §0.1, §0.2, §0.4 |
| append_entry cites | `[[key]]`: `read_by_reference` (doc_ref.rs:253-296) via `classify`; `[[key:TOKEN]]`: the same shape as `context_derived.rs:615-670` `entry_pack` (`query::documents_with_key` + `entry_sections` of the file), or the index's `entry(rel_path, token, ..)` table (schema.rs:115-122; read today only by refresh.rs:306 and tests) | without a port, after H1(a) `cites` takes paths only while its output is `[[key]]` |

## 3. `without_a_catalog_row` and `RefusalKind`

- `without_a_catalog_row` (boxes.rs:1951-1964): maps a `RecoverableError` whose message starts with
  `"unknown artifact id "` to "the entry file {path} of box `{box_key}` has no catalog row, so `doc`
  cannot rewrite it" + hint "run librarian(action=\"reindex\") so the catalog reads the file".
  Callers: boxes.rs:1355 (`box_set_with_tags`), boxes.rs:1891 (`rewrite_entry`), decisions.rs:229
  (`resolve_olds`). Sibling inline copy: decisions.rs:633-648 (`set_anchors`, message prefix
  `"no catalogued document has the id"`, same reindex hint).
- No production code emits either prefix (grep: only the test fakes cli/boxes/promote.rs:1548 and
  cli/boxes/write.rs:2363 emit "unknown artifact id"). Bug `2026-11-29-without-a-catalog-row-maps-an-
  unknown-artifact-id-error-that` records it. No test asserts either refusal text (grep for "has no
  catalog row" / "cannot rewrite it" / "so the catalog reads the file": production lines only).
- `RefusalKind` (tools/mod.rs:54-66): `HexNotHeld`, `HexNotInIndex`; field `kind` on
  `LibrarianRecoverableError` (:46-50), builder `with_kind` (:96-102). Producers: doc_ref.rs read_by_hex
  only. Consumers: write_target.rs:293 (`a_field_that_is_not_the_subject_cannot_name_it`),
  append_entry_derived.rs:111-133 (`cite_refusal`). Tests on the kind: write_target.rs:744, :767, :787
  (`a_hex_refusal_is_recognised_by_its_kind_not_its_text`, `a_field_role_not_a_field_name_decides_the_subject`),
  append_entry_derived_tests.rs:1262-1265. After H1(a) both variants collapse to one cause (a hex id);
  the key refusals that a box verb now meets (`read_by_reference`: unknown key :277-280, shared key
  :281-288, outside key space :271-276) carry no kind. The bridge drops `kind` (§0.3).

## 4. Tests that pin deleted behaviour, and the guards

Test counts per file (`#[test]`/`#[tokio::test]` lines, run_command grep): doctor.rs 315,
doctor/derived_tests.rs 32, doctor/umbrella_tests.rs 27, doctor/scope.rs 13, row_upkeep.rs 8,
doc_ref.rs 51, write_target.rs 18, get.rs 45, get_derived_tests.rs 25, preview/memory.rs 5,
status.rs 11, tracker_design.rs 12, find_derived_tests.rs 65, audit_doc_refs/mod.rs 47,
audit_doc_refs/legacy_id_tests.rs 6, link_scan/derived_report_tests.rs 17, delete.rs 12,
delete_derived_tests.rs 19, cli/doctor.rs 11.

Need a twin or a named dropped contract:
- get: `artifact_get_includes_provenance_keys` (get.rs:1945), `artifact_get_stale_when_commits_behind_horizon`
  (:1962) — twin if freshness moves to git; `get_includes_entry_collection_in_augmentation` (:1976),
  `memory_kind_does_not_deadlock_on_preview` (:1727-1760); get_derived_tests
  `old_catalog_facts_still_come_by_the_old_id` (:406-466),
  `an_augmentation_block_holds_the_prompt_the_shape_fields_and_the_timestamps_only` (:491),
  `a_get_of_an_augmented_file_with_no_row_keeps_its_shape_fields` (:572),
  `provenance_comes_from_the_newest_reviewed_event_only` (:626-654); g6_sweep_tests fixture (:217-285).
- preview/memory: `latest_observations_ordered_desc_by_created_at`, `no_observations_returns_zero_count_and_empty_list`,
  `observation_text_truncated_to_limit` die; `summary_*` two stay. `observation_text_truncated_to_limit` is the
  `cited_test` of ProbeRow `preview.observation_text` (cap_probe.rs:1074-1084, table comment :180):
  delete row + annotation + test in one commit (`probed_rows_cite_a_real_test`, tests/result_caps.rs).
  tests/result_caps.rs:152-158 uses it as a worked example in a doc comment.
- find: `augmented_true_keeps_documents_with_an_old_augmentation_row` (find_derived_tests.rs:1016),
  `a_cold_call_summary_counts_the_derived_documents` (:1053), `augmented_true_with_no_augmentations_still_reports_scope_and_catalog`
  (:2913), `augmented_zero_says_how_many_augmentations_the_catalog_holds` (:2934);
  read_gate_tests `find_refuses_before_it_touches_the_old_catalog` (:492).
- tracker_design: `default_response_fits_inline` (:600), `lists_existing_trackers_only` (:735),
  `overflow_hint_when_above_cap` (:788).
- status: `an_idle_catalog_reports_no_running_run_and_names_what_that_misses` (:231),
  `a_live_run_is_reported_with_its_counter` (:246), `a_dead_writers_row_is_separated_from_the_live_one`
  (:259), `a_corrupt_row_is_surfaced_rather_than_read_as_idle` (:281),
  `a_zero_total_run_does_not_divide_by_zero` (:300) — the `assemble` contract needs sidecar twins;
  `status_on_a_checkout_that_has_not_opted_in_is_unchanged` (:357, reads old rows at :384).
- audit_doc_refs/link_scan: legacy_id_tests (4 hex tests :61, :87, :114, :187);
  derived_report_tests `link_scan_reports_hex_ids_by_the_lint_verdict_live_with_their_key_dead_as_dangling`
  (:239), `link_scan_gives_no_cite_as_for_the_hex_id_of_a_document_whose_key_is_shared` (:511);
  audit_doc_refs/mod.rs `a_tracker_the_old_catalog_lacks_is_found_and_no_row_is_made` (:2700-2712).
- Hex door (floor, name contains "hex"): doc_ref.rs 13 (:612-2336), get_derived_tests 4 (:219, :298,
  :715, :739), append_entry_derived_tests 4 (:414, :473, :532, :1262), write_target.rs 4 (:423, :587,
  :690, :729), read_gate_tests 3 (:701-790), delete_derived_tests 2 (:186, :579), one each in
  augment/event_create/lifecycle_anchors/mv/update derived tests, timeline.rs:384,
  derived_read.rs:545, doctor/umbrella_tests.rs:281, artifact.rs `doc_schema_names_the_key_forms`
  (:1044-1056 asserts "16-hex" is in the schema), boxes.rs `find_entry_finds_an_entry_file_the_catalog_has_no_row_for`
  (:5267-5270 asserts `entry.id == artifact_id_from_abs`), cli/boxes/door.rs `hex_id_of` (:471-475).
  ~40 tests; most become one refusal test per field plus key-form twins that mostly exist already.
- doctor: ≥81 tests by name pattern (prune/rehome/repair_frontmatter/mint_slug/frontmatter_*/
  missing_file/row_behind/abs_path/backslash/dotdot/ads_colon/outside_managed/retired/sidecar/
  augmentation_decl/move_candidate/hidden_row/slug_coverage/catalog_health: 108 hits in 8 files, 97 in
  doctor.rs); derived_tests `a_checkout_whose_rows_are_not_maintained_lists_the_eleven_row_checks_as_not_run`
  (:1166; name says eleven, `ROW_UPKEEP_CHECKS` holds 10, :1132); umbrella_tests :476-706 (3 tests on
  `old_rows_maintained`); cli/doctor.rs `fix_prune_missing_leaves_delete_rows_stamped_librarian_doctor`
  (:570), `a_set_flag_reaches_the_args_map_with_its_value` (:355, rehome),
  `every_scanner_param_is_reachable_from_the_cli_or_named_as_omitted` (:302).
- `delete` Gone: delete.rs `delete_removes_the_file_and_keeps_the_old_row` (:499) and the call_gone
  tests (not enumerated; delete.rs 12 + delete_derived_tests 19 tests total).

Guards that trip:
- `the_live_writers_touch_no_old_catalog` (writers_boundary_tests.rs:134-147): green while delete.rs
  stays EXEMPT; when `call_gone` loses the catalog, empty `EXEMPT` (:24-29) and delete
  `the_scan_sees_the_catalog_use_of_the_exempt_writer` (:174-189, it says so itself);
  `the_exempt_list_names_only_writers` (:149-160) still passes with an empty list.
- `TOOL_SURFACE_CHAR_BUDGET` 44_710 (server.rs:6586), lower-only: removing `include_observations`,
  the four fix values and their text, `root`/`old_root`/`new_root`, doctor `offset`, "16-hex" in
  `id`/`cites`/`also_mutates` descriptions (artifact.rs:266, :408, :436) must lower it in the same
  commit; `cargo test --lib server::tests` per schema task.
- `CLAUDE_MD_BYTE_BUDGET` 6_550 (prompts/mod.rs:3222): trips only if CLAUDE.md is edited; E8-2 has no reason to.
- `instruction_surfaces_share_no_unlisted_passage` (prompts/mod.rs:3513): can trip on any guide
  rewrite that copies an 8-word passage between surfaces; also `no_guide_says_a_read_falls_back_to_the_old_catalog`
  (:5180) and `no_guide_denies_the_augmentation_sidecar` (:5301) pin guide wording.
- cap-class: `preview.observation_text` (memory.rs:10 + cap_probe.rs:1079); `doctor.outside_roots_display`
  (doctor.rs:1574 + cap_probe.rs:209/:670, cited test `outside_roots_by_project_collapses_to_the_top_ten_by_count`
  doctor.rs:13121) dies with `abs_path_outside_managed_roots`.
- `catalog_boundary_tests::the_old_write_side_files_are_gone` (:280): unaffected unless E8-2 adds files to it.

## 5. Agent-facing text naming the catalog / hex ids / reindex-so-the-catalog-reads

- Tool descriptions/schema: artifact.rs:193 ("Document catalog: …"), :245 (`augmented`), :266/:408/:436
  ("16-hex id"), :275 (`include_observations`); librarian.rs:59 ("doctor: catalog health report"),
  :60 (audit_log, E8-3), :50 ("backfill its commits"), :118, :122-125, :130.
- Refusals/hints: boxes.rs:1960-1962 and decisions.rs:640-645 ("has no catalog row … reindex so the
  catalog reads the file"); find.rs:1048-1053 and :1058-1066 ("This catalog holds …", "Augmentation lives
  only in the catalog DB" — false since sidecars); status.rs:139-144 ("in this catalog"), :172-176;
  tracker_design.rs:540 (`artifact_find`); get_derived.rs:68-73 `LINKS_NOTE` ("links recorded in the
  catalog alone … until the cutover", probably E8-6); delete.rs:144-151, :182-193, :226-231 (Gone texts);
  doc_ref.rs:305-343 hex refusal texts; append_entry_derived.rs:104-106 `CITE_BY_PATH`.
- Guides: `src/prompts/guides/librarian.md` 16 hits — :3 ("indexed by the librarian catalog"), :14-19
  (catalog index; 16-hex `id`), :151 (`reindex` "backfills its commits for `state_at`" — false, §7),
  :157 (doctor "catalog drift"), :160-184 (fix modes, "catalog-row checks read old rows"), :248-256
  (hex cites; "`delete` of a document whose file is gone drops its old-catalog row"), :298.
  `librarian-runtime.md` 8 hits (:3, :32, :36-47 "Where catalog state lives", :56).
  `progressive-disclosure.md` :184, :188; `iron-laws-detail.md` :234; `guide_index.rs:359` (doc comment).
- Manual (docs/manual/src): concepts/catalog-gc.md (9: GC, `catalog_health`, prune/rehome),
  entry-citations.md (5: :121-122 16-hex cite), artifact-cli.md (3), librarian-embedded.md (3;
  :128-129 "fills its commit history" not re-read this session), statement-validity.md (3:
  `catalog_health.entry_validity_scoped_by_project`), tools/overview.md (3: :105, :112, :113),
  artifact-move.md (2: :15 "A 16-hex id works only for a document the index holds"), link-scan.md (2:
  :24 `dead_id`), tracker-design.md:13, tools/memory.md:260, diagnostic-logging.md (2, not re-read),
  tracker-migration.md (11) and artifact-cutover.md (68) belong to E8-6.

## 6. Proposed split (dependency order)

T1 → T5 is the only hard edge (Gone-by-hex dies with the door); T2, T3 independent; T4a → T4b.

1. **T1 — the hex door closes (H1a) and the box verbs name entries by key** (largest risk; first).
   `classify` keeps `Input::Hex` and every resolver refuses it in one line with the key remedy:
   doc_ref.rs (`read_by_hex` → refusal; `ReadTarget.hex_input`, `id_note` in get_derived.rs:207-214;
   `old_ids` worktree read → `OldIds::for_root`), write_target.rs (Hex arm of `resolve_for_delete`,
   `a_field_that_is_not_the_subject_cannot_name_it`), append_entry_derived.rs (`cite_by_id` → refusal;
   decide `[[key]]`/`[[key:TOKEN]]` cites), `RefusalKind` (one variant or a key variant),
   boxes.rs `entry_handle`/`names_entries_by_key` → key always, `without_a_catalog_row` + decisions.rs:633-648
   reworded on a kind carried through `bridge_recoverable_error` (adapter.rs) / door.rs; schema text
   (artifact.rs), budget. ~10 prod files, about −250/+150 prod lines; ~40 tests rewritten or deleted.
   Needs the §0.4 ruling on `id` in answers.
2. **T2 — the doc/librarian readers** (get observations/augmentation/commits, find `augmented` +
   `entry_collection` + summary, tracker_design walk, status old rows, preview/memory observations +
   ProbeRow, audit_doc_refs/link_scan live ids). 9-11 prod files (get.rs, get_derived.rs, find.rs,
   find_derived.rs, tracker_design.rs, status.rs, preview/memory.rs, audit_doc_refs/mod.rs,
   link_scan/derived_report.rs, cap_probe.rs, cli/doc.rs, artifact.rs schema), about −300/+150 prod;
   ~25 tests. Optional sub-step: if freshness moves to git, delete `backfill_commits` and its 3+ reindex tests.
3. **T3 (T4a) — doctor fix modes and row-upkeep**: four fix arms + helpers (prune_dead_root,
   derive_dead_roots, count_dead_root, validate_*, rehome_call, scan_frontmatter_id_mismatches),
   `scan_artifact_paths`, `scan_frontmatter_status_mismatches`, check_* helpers, `is_row_upkeep`,
   `stopped`/`skip_row_upkeep_under`/`ROWS_NOT_MAINTAINED`, `row_upkeep.rs` (237 lines),
   `outside_roots_*` health keys, doctor `offset`, cap-class `doctor.outside_roots_display`, CLI flags,
   schema. Doctor prod ~−1,500 lines (estimate), tests ~−4,000 lines (≥81 tests).
4. **T4 (T4b) — doctor catalog-only checks and the population**: `scan_retired_objects`,
   `scan_commits_git_root`, `known_workspace_roots`, augmentation/sidecar scans → derived problem kinds,
   catalog_health gc/slug/move keys (keep the block's non-catalog keys; rename only with a ruling),
   `DocSource::documents` SQL half (16 call sites lose `sql`), `DoctorScope::new` `cross_root_cites(conn)`
   → derived, `terminal_status_with_caveat` query_row, then `call` stops locking the catalog
   (except `export_augmentations`, R2). doctor.rs + scope.rs + population.rs; prod ~−800/+150; tests large.
5. **T5 — `delete` Gone, the writer guard, residue and text**: rule on `call_gone` (after T1 only the
   key path is left: a deleted committed document has no old row to drop → refuse in one line or answer
   "nothing to delete"); empty `EXEMPT`, delete the exempt-scan test; text pass over §5 (guides, manual,
   find/status hints, LINKS_NOTE if E8-2 owns it); `sidecar_unparseable` false sentence; carried dead items.

## 7. Where the roadmap and the tree disagree

1. E8-1 row says it "ports the `slug:local` entry-citation resolution to the derived index"; the tree
   did not port it — `slug:local` is refused as an unresolved path (append_entry_derived.rs:77-100,
   test :614-636). The "What the scout found" bullet citing append_entry_derived.rs:104-106 as
   `resolve_cite_ref(&cat.conn, raw)` is stale: those lines are now `CITE_BY_PATH`.
2. E8-2 row: "the five `doctor fix=` modes … (R2 keeps `export_augmentations`)" — five modes exist
   including `export_augmentations` (doctor.rs:1996-2225), so four are deleted.
3. E8-2 row lists `catalog_degraded`; it is gone (0 grep hits; memo says strike it). E8-6 row still lists it.
4. "Found while executing E8-0 / E8-1" file-provenance item is done: `key_index` is git-based
   (file-provenance.py:566-580), `catalog_live_paths` is gone.
5. Row-upkeep count: roadmap "ten" = code (doctor.rs:187-201, derived_tests.rs:1132); E8-1c D1 says
   "11 doctor checks" and a test name says "eleven" (derived_tests.rs:1166).
6. The "catalog-health block" is not catalog-only (§1 doctor); deleting it whole would drop
   `declared_roots`, `archived_fix_shas`, etc.
7. reindex.rs:286-287 and librarian.md:151 say the `commits` table backs `state_at`; state_at passes
   `topo_distance_from_head: None` (state_at.rs:313, :467) and reads no commits. `get` is its only reader.
8. Not named by any slice: `gc::maybe_reconcile` per librarian call (adapter.rs:377-380);
   `backfill_commits`/`delete_orphan_repos`/temp guard in reindex (E8-1c D5 hands them to E8-2/E8-3,
   the E8-2 row does not list them).
9. H1 text says (a) is "consistent with D11" and "decides the hex door only"; the tree shows it also
   decides box entry handles (§0.1), keyless/shared-key addressing (§0.2) and the `id` fields of answers (§0.4).
10. "reword the `without_a_catalog_row` refusals with the typed `RefusalKind`" — the kind is lost at
    `bridge_recoverable_error` (adapter.rs:1166-1174) before the box layer sees it.

Not re-read this session: `get_table::load_root_and_rel_path`, `ReplayedState.seeded_from_current_row`,
`timemachine_full_chain`, `scope_fallback`, manual librarian-embedded.md:128-129, diagnostic-logging.md,
the ADR on dead artifact-id citations, `old_row.rs` `row_id_at` body, `cross_root_cites` past :705.

Ledger checked: quality/bugs `2026-11-29-without-a-catalog-row-maps-an-unknown-artifact-id-error-that`,
`2026-12-02-reindex-at-scope-project-backfills-no-commit-history-from-a`,
`2026-11-26-e7c-1-minors-three-test-and-comment-gaps-the-link-argument` (doc_ref.rs anchor),
`2026-11-26-a-derived-create-that-fails-after-the-file-is-published` (create.rs anchor).
