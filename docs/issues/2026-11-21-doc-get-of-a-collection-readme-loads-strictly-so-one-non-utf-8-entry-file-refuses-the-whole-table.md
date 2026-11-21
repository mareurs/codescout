---
id: '5cee997fc541c130'
kind: bug
status: open
title: 'BUG: `doc(action="get")` of a collection readme loads the collection strictly, so one non-UTF-8 entry file refuses the whole table'
tags:
- cluster/unclassified
- librarian
- lifecycle
opened: 2026-11-21
owner: marius
related: []
severity: low
unverified: 'read from src/librarian/tools/get_table.rs:46, not run: no call of doc get on a collection with a non-UTF-8 entry file was made'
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

Decision needed, not implemented. Option A: `get_table` uses `load_collection_dir_lenient` and adds an `unread: [{path, reason}]` field next to `table`, as the box verbs do. Option B: keep the refusal and say so in the `doc` guide. The box verbs' rule (a tolerated file is never silent) points at A. Status stays `open`.

## Tests added

N/A: not fixed yet. Proposed: a collection with one non-UTF-8 entry returns the table of the others and an `unread` entry for the file; a clean collection's response is unchanged.

## Workarounds

`codescout box <key> list` reads the rest of the box and names the unread file; re-encode or remove the file the refusal names.

## Resume

Decide A or B. For A: switch the load in `get_table.rs:46` to `load_collection_dir_lenient`, add `unread` to the response and to the `entry_filter` path, and add the test above. Check the `doc` guide text for a claim that `get` refuses on an unreadable file.

## References

- `src/librarian/tools/get_table.rs`, `src/librarian/lifecycle/collection.rs`
- `docs/issues/2026-11-21-one-entry-file-that-is-not-utf-8-makes-list-show-find-and-check-refuse-the-whole-box.md`
- `docs/superpowers/plans/2026-11-21-box-unreadable-entry-file.md`
