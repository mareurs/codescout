---
kind: entry
status: open
title: 'Lifecycle code: open defects and parked items copied from an archived memory topic (2026-11-14)'
created: 2026-12-13
direction: collections
entry_kind: residual
log:
- '2026-12-13 open created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
source: memory topic tracker-lifecycle-parked-items
status_since: 2026-12-13
---

Copied on 2026-12-14 from the memory topic `tracker-lifecycle-parked-items` (written 2026-11-14, partly checked 2026-11-27) when that topic was archived. **Not re-verified against the current tree:** re-check an item before you act on it. Only the key-uniqueness defect has its own file (`docs/issues/2026-11-14-lifecycle-create-checks-key-uniqueness-then-writes-so-parallel-creates-can-share-a-key.md`). The rest of the topic is archived as the entry `tracker-lifecycle-what-is-built-and-what-is-parked-updated` and its parts in `knowledge/reference`, closed `dropped`.

## Parked from tools part 1 (rulings were in the SDD ledger, which dies with its worktree; this is the copy)
Rulings that cost something if wrong:
- Windows: the nested-worktree narrowing (`door_root` on the first containing root) probably does not apply when the catalog spelling is `//?/C:/..` and the root is native `\\?\C:\..`; the nested-worktree entry then takes the generic path silently. Unverified, no test.
- `extra:{}` + `body_edits` on an entry takes the generic path and re-serialises the frontmatter (key order, YAML comments, flow lists become block lists; values kept). The same patch did this before tools part 1. One-line fix: drop an empty `extra` before the generic path. `extra:{}` + `commit_refresh` is refused as EmptyUpdate (the old code did too).
- A lifecycle-looking path with no `.git` between the root and the file still takes the generic path.
- An unreadable `.md` in the loaded folder fails the strict load, so one bad sibling blocks a status update on another entry of that collection (spec-consistent with scan.rs). `load_collection_lenient` and `load_collection_dir_lenient` (`lifecycle/collection.rs`) now read the rest; whether every caller uses them was not checked.
- `resolve_status` order changed (Task 6): a bad bug status plus another fault reports the status error first. Cheap restore: default status in the call, `resolve_status` in `write_new` after `enforce_on_create`.
- Collection create refuses tags; a collection cannot be tagged at create.
- A bare `doc(get)` on a readme whose file is unreadable is refused (one extra call, `full=true`), where before it returned prose.
Open defects, none loses data:
- Key uniqueness is check-then-write: concurrent `ledgers/k` and `streams/k` creates both pass (the doctor can see it). A narrow cross-process window lets a reindex attach the loser's slug or augmentation to the winner's file.
- `path exists: <rel>` has no remedy and is wrong for a row with no file (create.rs ~768); tags are cleaned on update but not on create; `revisit_by: null` is refused on update and accepted on create; a null-valued required field reads `missing field X`.
- `NotACollectionDir`/`Unreadable` texts print the machine root; `portable_reason` is duplicated (collection.rs, scan.rs), has drifted, and misses Windows `\`; `TreeProblem` Display does not escape control characters in paths.
- A collection folder that is a symlink out of the root is walked before it is refused; `has_readme` (now `lifecycle/box_folder.rs`, and a second one in `relayout.rs`) hid I/O errors when written, not rechecked; the BadKey text is wrong for a hex16 key.
- Wording and docs: Task 7 remedy texts (BadKey echoes a raw key, Ambiguous/NotFound tell an entry create to pass a folder, the top-level refusal reads awkwardly); Task 9 archived-collection remedy, `UpdatePatch` fields not destructured exhaustively, `original` is the post-update text for the shrink-guard baseline, `problems_text` belongs in `lifecycle/write.rs`, one doc comment misses a refusal; Task 10 `librarian.md` filter paragraph, `entry_total` described as matches (it counts rows considered), the stale-row `full=true` remedy points at a missing file; `SCHEMA_KEYS` doc claims readme order but render is BTreeMap order; `new_entry` accepts a title with a newline (collection create refuses it).
- Test gaps: `contains(...)` assertions in `get_table_tests.rs` that would also pass if a heading were ignored; a census blind spot for a future `skip_serializing_if` field on `EntryRow`; `dirs.sort()` untested; no test of the take-back cascade with augmentation; a few missing blank lines (write.rs, schema.rs, table.rs, collection.rs, get_table_tests.rs).

## Open design inputs for the L-B2 plan (from the write-core final review)
- I-1 (closed by tools part 1: `update_entry` is the one combined update), I-2 (closed: a past `revisit_by` is refused), I-3 (closed: `valid`, `tags`, `title` are settable; `entry_kind` stays fixed), M-4 and M-5 (closed: problem texts name the remedy; a blank body is the template). Still open: M-6 tags normalisation on create (see Open defects), M-7 reopening an archived entry gives `NonTerminalArchived` (the remedy text for an archived collection is a Minor above).
- Cosmetic, not fixed: `NewEntry` has no `Debug`, `set_date` should be private, the lifecycle `mod.rs` doc does not mention writing, `write/tests.rs` is long (split along its section markers if more tests arrive).
- Rules held by the core: Call A (`change_fields` may delete a stray key the document carries, refuses one it does not); Call B (`change_status` stays strict about a stray key).

## Parked, not in any plan yet
- A `Finding::subject()` accessor would help the doctor (L-B2 part 2).
- `portable_reason` strips the root with a literal `/` (Windows, symlinked root): display only.
- `Promoted  from` (double space) counts as forward; label vocabulary belongs to the builder.
- Lifecycle tools part 1 is built (section above). The tools that address a collection by key and `doc(move)` as a key rename wait for identity Plan E: every `doc` action still takes a 16-hex `id` (F-3 in the session log); per the operator (2026-11-14) a note on a shared document stays a catalog row until the entry-document tool exists. C1, C2 and C3 landed; D was being built (feat/cutover-tool-20261114); E was not planned. On 2026-11-27 `src/librarian/cutover/` is in the tree and a branch `integration/identity-e4-e8-20261117` exists; whether E is done was not checked.
- Plan L-E (migration): `statements::parse_rests_on` should read through `relations()`; `is_bold_field_label` was duplicated in `relations.rs` and `statements.rs` (only `statements.rs` defines it now); the loose file `docs/trackers/temp/artifact-identity-refactor.md` must move to `temp/artifact-identity-refactor/readme.md`; legacy `[[collection:R-91]]` citations: the identity session agreed its cutover rewrite emits `[[entry-key]]` for tokens that become entries.
- `table::render_markdown` escaping edge cases (title `\[a](b)` makes a working link; `\|` loses its backslash) matter only if a table is written to a file; bare tokens like `R-91` in a title still parse as `Reference::Bare`.
- No default `review_every` exists; writer collections should use `key_style: name`.
- `tests/worktree-remove.sh`: a failed exit assertion prints `want` and `got` but not `$ERR`. Bug `3c919d925fa383fe` (one red gate run, cause not established) would have been diagnosable with it. Not applied.
