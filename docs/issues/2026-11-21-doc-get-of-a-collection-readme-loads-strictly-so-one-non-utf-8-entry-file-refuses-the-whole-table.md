---
id: '5cee997fc541c130'
kind: bug
status: wontfix
title: 'BUG: `doc(action="get")` of a collection readme loads the collection strictly, so one non-UTF-8 entry file refuses the whole table'
tags:
- cluster/unclassified
- librarian
- lifecycle
closed: 2026-11-22
opened: 2026-11-21
owner: marius
related: []
severity: low
unverified: 'CLEARED 2026-11-22. Was: read from src/librarian/tools/get_table.rs:46, not run: no call of doc get on a collection with a non-UTF-8 entry file was made.'
---

# BUG: `doc(action="get")` of a collection readme loads the collection strictly, so one non-UTF-8 entry file refuses the whole table

## Summary

`doc(action="get")` on a lifecycle collection readme returns the collection's entry table. `src/librarian/tools/get_table.rs:46` loads the collection with `load_collection_dir`, the strict loader. One entry file that cannot be read as UTF-8 therefore makes the call refuse the table, although `codescout box <key> list`, `show`, `find` and `check` read the rest of the same box since the lenient loader landed.

## Class fit

No class of the roster names this trait. The refusal is loud and names the file, so it is neither partial nor presented as complete; what is missing is a way to read the rest of the collection through the `doc` door, as the box verbs now do. Stays `cluster/unclassified`.

## Symptom (Effect)

Not observed at runtime; read from the code. For a collection whose folder holds one entry file with the bytes `\xff\xfe` in its body, `doc(action="get", id=<readme id>)` is expected by the box verbs' rule to return the table of the other entries and name the unread file. By the code it returns the load refusal (`load_refusal`) and no `table`.

## Reproduction

By hand: put a file with the bytes `\xff\xfe` in the body of one entry of any collection, then call `codescout doc get <readme id>` (or `doc(action="get")`). Compare with `codescout box <key> list` on the same collection. Read on `experiments` at `1b4c173f7`.

## Environment

Linux, Rust, `experiments` at `1b4c173f7`.

## Root cause

- `get_table.rs:46` calls `load_collection_dir(&root, &placement.collection_dir)`. `load_collection_dir` is the strict loader and refuses a collection when any file cannot be read (`read_docs` in `src/librarian/lifecycle/collection.rs`).
- The lenient pair `load_collection_lenient` and `load_collection_dir_lenient` exist since the fix of `docs/issues/2026-11-21-one-entry-file-that-is-not-utf-8-makes-list-show-find-and-check-refuse-the-whole-box.md`; this reader was not in that plan's scope (the plan covered the box verbs).
- The same module serves `entry_filter` from the same rows, so a filtered `doc get` refuses too.

## Evidence

Found by the whole-branch review of `fix/box-unreadable-20261121`, which classified every caller of the strict loaders: writers (`create_lifecycle.rs`, `lifecycle_update.rs`, `run_verb.rs`, `trackers.rs` migration apply and check) must see every file and stay strict; `get_table.rs` is a reader.

## Hypotheses tried

1. **Hypothesis:** the table of a collection with an unread file should stay refused because the table is a "complete" view. **Test:** read `ReadmeTable` and the `entry_filter` path. **Verdict:** open: the table has no field for unread files, so a lenient load needs an `unread` list in the response (the box verbs say `N file(s) not read`), or the refusal stays by decision. **Evidence link:** Root cause.

## Fix

Option B, as decided by the operator on 2026-11-21: `doc(action="get")` of a collection readme keeps loading the collection strictly, so an entry file that cannot be read still refuses the table. Not fixed on purpose: the `doc` door returns data to programs (`entry_filter` is served from the same rows), and a program that reads rows must never get a partial population without knowing. The box verbs print for a reader who sees the footer, which is why they read the rest.

What changed is the refusal. `load_refusal` (`src/librarian/tools/get_table.rs`) adds the remedy `codescout box <key> list` reads the rest of the collection and names the file, to the text of `CollectionLoadError::Unreadable`, only when it is true: the collection is live (not archived) and `load_collection_lenient(root, key)` succeeds. The guard loads by key, as the verb does, so a key that lives in two live lifecycle folders (`Ambiguous` for the verb) gets no box remedy. An archived collection, an unreadable readme or folder, and a nested readme that cannot be read get the plain text. The text keeps the `<problem>; <remedy>` convention with one `; `.

Known limit: a collection loaded from a legacy workspace root (`managed_roots`, not the session's checkout) is not the one `codescout box` reads from the shell's directory; the remedy can name a different repo there. Rare; not guarded.

## Tests added

`src/librarian/tools/get_table_tests.rs`: `an_unreadable_entry_file_of_a_live_collection_names_box_list` (the refusal names the file and `codescout box <key> list` with the real key, no table), the archived collection and the nested unreadable readme (no box remedy), `an_unreadable_entry_file_of_a_key_in_two_live_folders_names_no_box_remedy` (red against a guard that loaded by folder), and one `; ` in every text. A collection with no unreadable file keeps its table (the existing tests). The merged tree passed `./scripts/gate.sh` before the rebase (Python, fmt, clippy, lean and default lanes exit 0); after it, 25 `get_table` tests and the prompt, `claude_md`, taxonomy, result-cap and lifecycle tests passed.

## Workarounds

`codescout box <key> list` reads the rest of the box and names the unread file; re-encode or remove the file the refusal names.

## Resume

None. Closed as `wontfix`: the strict load is the decision, the refusal now says how to read the rest. Reopen if a program-facing consumer needs the table of a damaged collection: then add an `unread: [{path, reason}]` field and a visible line in `table`, and load with `load_collection_dir_lenient` (option A of the first version of this file).


## Fix provenance

- **SHA:** `246daf3d2` (`experiments`)
- **patch-id:** `2baf8b860d8a55f94452425137645175d7882b11`

## References

- `src/librarian/tools/get_table.rs`, `src/librarian/lifecycle/collection.rs`
- `docs/issues/2026-11-21-one-entry-file-that-is-not-utf-8-makes-list-show-find-and-check-refuse-the-whole-box.md`
- `docs/superpowers/plans/2026-11-21-box-unreadable-entry-file.md`
