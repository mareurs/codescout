---
kind: entry
status: fixed
title: rel_path_for is not injective, so two documents can share one augmentation sidecar and the second overwrites the first
closed: 2026-11-24
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-24 open -> mitigated codescout:ff325b62-5287-4318-9995-60cd55853f6a'
- '2026-12-20 mitigated -> fixed codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: med
status_since: 2026-12-20
unverified: 'Not established: whether any real repository holds two documents that collide; what a pre-existing sidecar from another document does to the export (no test, no owner in the file); the order of rows reversed (the new test runs one order). The cause was read from the code and is now shown by a test for the same-run case only.'
---

## Summary
`augmentation_sidecar::rel_path_for` joins the components of a repo-relative path with `-`. `docs/a-b.md` and `docs/a/b.md` both give `docs/augmentations/docs-a-b.yaml`. Its doc comment says the mapping is injective. It is not. A writer that checks only whether the sidecar exists in `HEAD` overwrites the first document's sidecar with the second one's.

## Symptom (Effect)
Two documents are stamped `expects_augmentation:` with the same sidecar path. The sidecar holds the shape of the document that was written last. The first document's catalog shape is lost, and its export item reports success.

## Reproduction
Not run. Read path:
- `src/librarian/augmentation_sidecar.rs:89-105` `rel_path_for`: `rel.with_extension("").components()` mapped to strings, `join("-")`. `a-b` and `a/b` give one stem.
- `src/librarian/tools/doctor.rs:2054-2083` `export_augmentation_sidecars`: checks the target path, not whether another document in the same run already claimed it.
- The cutover planner (`src/librarian/cutover/plan.rs`, Plan D Task 6) calls `sidecar_rel` for each final path and inserts a `FileChange` per path. The review found the same overwrite there; Task 6 fix round 1 guards the planner only (both documents become `unrecoverable`).

## Environment
Branch `feat/cutover-tool-20261114`, base `4c30def22`.

## Root cause
The mapping chose a readable, "reversible by eye" name over a collision-free one. Hyphens are valid in both file stems and folder names, so the join cannot be reversed. Renames to canonical stems (Plan D) make hyphenated stems more common.

## Evidence
Plan D Task 6 review (Opus, 2026-11-15), Critical 1. Code read as listed above.

## Hypotheses tried
None.

## Fix
Partly done in a44d54602: `doctor(export_augmentations)` gives a sidecar path to the first document by path and refuses a second one that maps to it (in `failed`, naming both; a dry run reports it too; nothing is written or stamped for the refused one). Not done: a sidecar that already exists on disk from another document (the file holds no owner, so the export cannot tell it from its own); the mapping itself. The doc comment of `rel_path_for` no longer says it is injective (891aa2557). Options for the rest: make the mapping injective (escape `-` inside a component, or use a path separator that cannot occur in a component), or keep the name and refuse a second claim in every writer. Changing the name moves every existing sidecar and needs a migration decision.

## Tests added
`export_augmentations_refuses_a_second_document_that_maps_to_the_same_sidecar` in `src/librarian/tools/doctor.rs` (red before the guard, on assertion; two mutations of the guard each killed). It runs with the rows in path order only (`a-b.md` before `a/b.md`); the order reversed is not tested. A pre-existing sidecar from another document has no test.

## Workarounds
Do not keep two documents whose paths differ only in `-` versus `/` at the same position.

## Resume
Decide the mapping change (moves every existing sidecar, needs a migration) or an owner field in the sidecar (then the export can refuse a file that another document holds). The cutover planner and the doctor export now both refuse the collision inside one run. Callers read 2026-11-22: `tools/augment.rs:1339` is a test helper, not a writer. `cli/trackers.rs:311` stops when two sources both have a sidecar, but one source with no sidecar of its own reads the prompt of another document that maps to the same name. `tracker_migration/plan.rs:500` adds the derived sidecar path of every source to `deletes` under `sidecar = retire`, and `cli/trackers.rs:1436` deletes any such path that exists on disk, so a source with no sidecar can delete the sidecar of `docs/a-b.md`. Not reproduced; read only. The plan has the source text, and `cutover::sidecars::declared_sidecar` reads the declared path from it, so a delete guarded by the source own declaration is possible; the fixtures of the plan tests do not declare it and would change. Fixed for the retire delete in 970827aa6 (patch-id 3100e5bcf52d3d90cc0577210e8a14de82f8c185): `retired_sidecar` deletes only the sidecar the source declares at its derived name, `check` (`left_on_disk`) reads the same rule; test `retire_deletes_only_the_sidecar_the_source_declares` was red before. The read at `cli/trackers.rs:311` is fixed in 8d0deb18b (patch-id 73adf5148128a6136c1322d10ad663f598cb6aec): the inventory reports a sidecar only when the source declares it; test `a_sidecar_the_source_does_not_declare_is_not_its_sidecar` was red before (it reported the prompt of a stranger sidecar). Still open: the `watched` set at `cli/trackers.rs:1249` (over-approximates, harmless), a sidecar already on disk from another document in the doctor export, and the mapping itself.

## References
- `docs/superpowers/plans/2026-11-14-artifact-identity-plan-d-cutover-tool.md` (Task 6, D-R24)

## Closed

The mapping stays non-injective, so this is `mitigated`, not `fixed`. Every writer now refuses to replace a file another document holds.
Done earlier: the doctor export and the cutover planner refuse a second claim inside one run (a44d54602); the retire delete and the inventory read declare-check the sidecar (970827aa6, 8d0deb18b).
Done 2026-11-24 in bbaa75085 (patch-id 00e4d09e60bce31a9d97aedfe8f8bbecea1b83ad), merged in a2f6a3d27: a sidecar carries `owner: <repo-relative path>`. The export sets it and refuses a file on disk that names another document which still exists (`refuse_foreign_owner`); a file whose owner is gone (a moved document) or that names none is taken, and the rewrite records the owner. `write_through` keeps the committed owner, so a rewrite does not drop it and a no-change call stays a byte no-op. Tests: export_augmentations_refuses_a_sidecar_on_disk_that_names_another_existing_owner, export_augmentations_takes_a_sidecar_whose_owner_is_gone_or_never_named, export_augmentations_records_the_owner_in_a_new_sidecar, write_through_keeps_the_owner_of_the_sidecar_it_rewrites. The first three failed before the code for the stated reasons. Full gate green on bbaa75085.
Done 2026-11-24 in 3ddfcb795 (patch-id d7ac071beab70a1e4959089b69dbe799d28144a7), merged in 2b7142bb4: the cutover planner records `owner` in the sidecar it exports (`plan_shape`). The owner line cites the document path, so `is_code_evidence` now reads `docs/augmentations/` as data; before that, every exported sidecar froze its own document for D-R26 (`a_defined_entry_gets_its_missing_field_in_a_block_and_the_commit_is_a_fixed_point` went red on `frozen: code names its path`). Full gate green on 3ddfcb795.
Still open, by design: a sidecar written before the field existed names no owner, so the export cannot tell it from its own and takes it as before; the planner does not refuse a committed sidecar that names another document, because it has no file system to ask whether that owner still exists (residual filed); the mapping itself and its migration are not changed.

## Closed 2026-12-20: fixed, nothing writes a sidecar any more

No product code writes an augmentation sidecar at HEAD. `src/librarian/augmentation_sidecar.rs` has `read`, `read_in` and `render`, and `render` is called only from that module's own tests. `export_augmentations` was removed in 604bf15e0 and the sidecar writer in ecf03b636; `src/librarian/cutover/` is gone; the refusal text at `src/librarian/tools/params_refusal.rs:15-45` says codescout does not write augmentations. The defect named in the title (two documents share one sidecar and the second write overwrites the first) is therefore not reachable.

Residual, named: `rel_path_for` (`augmentation_sidecar.rs:81-97`) is still not injective; its remaining callers only name a path or guard a delete (`params_refusal.rs:29`, `tracker_migration/plan.rs:155-158`). The tests the section above names (`export_augmentations_*`, `write_through_keeps_the_owner`) no longer exist, and `3ddfcb795` is not a valid object (its merge `2b7142bb4` is an ancestor).

## Fix provenance

- **SHA:** `ecf03b636` (`experiments`)
- **patch-id:** `8897bb14e493e0744b0507ccc0221796c0120895`
- The commit removes the sidecar writer from `src/librarian/augmentation_sidecar.rs`; the export was removed earlier in `604bf15e0`. Verified at HEAD on 2026-12-20 by reading the module (`read`, `read_in`, `render` only) and grepping for callers of `render`.
