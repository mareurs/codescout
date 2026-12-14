---
kind: entry
status: dropped
title: 'Tracker lifecycle: Parked from tools part 1 (rulings were in the SDD ledger, which dies with its worktree; this is the copy)'
closed: 2026-12-13
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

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

**Part of:** [[tracker-lifecycle-what-is-built-and-what-is-parked-updated]]

## Closed

Archived 2026-12-14 at the operator's word. A build log of the tracker lifecycle plans of 2026-11-11 to 2026-11-14; the code it describes is in src/librarian/lifecycle/ (checked: CHECK_NAMES and the write functions match). Its unfiled open defects and parked items are copied to runtime/residuals, entry 2026-12-13-lifecycle-code-open-defects-and-parked-items-copied-from-an.
