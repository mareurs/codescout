---
kind: entry
status: fixed
title: doc(move) that renames a file stem rewrites none of the [[oldkey]] citations in other documents
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:aa3454c4-0a4b-4366-80af-78f3a68c2c28'
severity: low
status_since: 2026-11-22
unverified: 'Read from the code, not run. Not established: what the move response lists for a real [[oldkey]] citation (no call made), what link_scan or the entry_cite rows do after the rename, and whether Plan D has already ruled on a rewrite. The Plan D scope was not read.'
---

## Summary
A key is the lowercase file stem (`key_of`, `src/librarian/identity/key.rs`). A `doc(move)` that changes the stem therefore changes the document's key. `move` rewrites no citation: other documents that cite `[[oldkey]]` keep the old text. The caller is told to re-point them by hand. Plan D needs a rewrite, or a decision not to need one, before it relies on keys.

## Symptom (Effect)
After `doc(move, new_rel_path=".../renamed.md")` for `.../original.md`, a document that holds `[[original]]` still holds it. The key `original` no longer names a file.

## Reproduction

Measured 2026-11-22 on `experiments`. Seven tests written before the change failed for the expected reason (the response had no `key_changed`, and the citing file kept `[[2026-09-13-example-bug]]`). The first is `a_move_that_changes_the_key_rewrites_the_key_citations_of_other_documents` in `src/librarian/tools/mv.rs`. All pass after the change.

## Environment
experiments at fe5370c2f.

## Root cause

`move` was designed before keys. It reported the inbound citations (paths, slugs and ids) and left the edit to the caller, which is the workflow in `get_guide("tracker-conventions")` § Archive. Keys add a citation form whose target name moves with a rename.

Correction found while fixing it: a key is the lowercase stem only for an ordinary file. For a `README.md` it is the folder name (`key_of`, `is_folder_index`), so a move that keeps the stem can still change the key. The trigger is the two keys differing, not the two stems.

## Evidence
- Plan C1 execution state, "Next steps": `doc(move)` stem rename leaves `[[oldkey]]` cites stale; a Plan D precondition.
- The move response reports the citing files, so the work is visible. It is not done.

## Hypotheses tried
None. Found by the Plan C1 whole-branch review (N-5).

## Fix

`rewrite_key_citations` in `src/librarian/tools/mv.rs`, called from `call` after the rename, the re-key and the graft. It reads the key space (`.codescout/key-space.toml`), lists the markdown files of the checkout with `list_checkout_paths`, and rewrites `[[oldkey]]` and `[[oldkey:TOKEN]]` with `rewrite_record_citations` through `write_catalogued_file`. The moved file and files under `archive/` are included. A subtree outside the key space is neither a holder nor rewritten.

The rewrite is withheld, with the reason in `key_rewrite_skipped`, when another document holds the old key, when another holds the new key, when the destination has no key or lies outside the key space, when the key-space file does not read, or when the managed root is not the top level of its git checkout. A file the write door refuses is listed in `key_citations_failed` and the rest are still rewritten.

The response gains `old_key`, `new_key`, `key_changed`, `key_citations_rewritten`, `key_citations_failed`, `key_rewrite_skipped` and `stage_also` (the edited files other than the moved one, absolute, to be staged with the move). `tracker-conventions` § Key citations says so, and `SECTION_WAIVERS` holds it as pull-only because serving it from the move call put the tracker-archive emission 750 B over its ceiling.

## Tests added

Nineteen tests in `src/librarian/tools/mv.rs`, among them `a_move_that_changes_the_key_rewrites_the_key_citations_of_other_documents`, `a_key_another_document_still_holds_is_not_rewritten`, `moving_a_folder_index_to_another_folder_changes_its_key`, `a_markdown_file_whose_name_is_not_a_key_is_still_rewritten`, `a_subtree_outside_the_key_space_is_neither_rewritten_nor_a_holder`, `a_managed_root_below_the_git_top_level_rewrites_nothing` and `stage_also_names_the_files_the_rewrite_edited`. Mutation probes: three mutants of the first version and seven of the second were each killed by a test (`scripts/mutation-probe.sh`; one probe printed no verdict in a serial run and was killed when run alone).

## Workarounds
Keep the stem when moving. After a stem rename, grep for `[[oldkey` and edit each file, in the same commit as the move.

## Resume

Fixed. Limits left on purpose, none of them a regression:

- A git-ignored markdown file that holds `[[oldkey]]` is not rewritten: the listing uses `--exclude-standard`.
- A citation qualified with this repository's own name (`[[codescout/oldkey]]`) is not rewritten: `rewrite_record_citations` rewrites only unqualified citations. No instance exists today.
- A peer's write to a citing file between its read and the rewrite is lost, the same window every writer through the door has.
- Each rewritten file's catalog row keeps its old `file_sha256` until the next reindex re-upserts it (`doctor` reports `row_behind_file` meanwhile).
- `files_mentioning` (the path-citation scan) runs `git grep -l` without `-z`, so a path with a non-ASCII byte comes back quoted. That is a separate defect of the old field `inbound_path_citations`.

## Fix provenance

- **SHA:** `dac695397` (`experiments`)
- **patch-id:** `1c56311d576797551873f03beed250b3d964ea8d`

The review of that commit found two defects, fixed by `3ac102560` (patch-id `7ba368580436f28b14d3ce89a7f3aebaf622d1ae`) and pinned by `d2e586523` (patch-id `f7bd6839d0c5e15520f7936afe589c5e372f6724`). All three are on `experiments`.

## References
- `src/librarian/tools/mv.rs` (`call`, `citations_with_dated_flag`, `stem_preserved`)
- `src/librarian/identity/key.rs` (`key_of`)
- `docs/research/2026-11-13-artifact-identity-plan-c1-execution-state.md`
