---
kind: bug
status: fixed
tags:
- cluster/unclassified
- box
- cli
- librarian
closed: 2026-11-21
opened: 2026-11-21
owner: marius
related: []
severity: low
unverified: 'CLEARED 2026-11-21. Was: check refusing the same box is read from src/cli/boxes/check.rs:50, not run; list and show are read from the shared loader, only find is pinned by a test.'
---

# BUG: one entry file that is not UTF-8 makes `list`, `show`, `find` and `check` refuse the whole box

## Summary

`load_collection` reads every file of a box folder and returns an error when one entry file cannot be read, so a single entry that is not UTF-8 makes every core verb of that box answer `NOT SHOWN`. The refusal names the file, so nothing is hidden. But `check`, the verb that reports the findings of a box, uses the same loader, so no verb of the box can report or work around the bad file.

## Class fit

No class of the roster names this trait. The loader refuses on purpose: its own comment says a collection read without one of its files would be a wrong one. The refusal is loud and names the file, so the answer is neither partial nor presented as complete, which rules out `IC-13` and `IC-18`; the write and peer classes (`IC-1`, `IC-17`) do not apply. What is missing is a way to read the rest of the box, and to name the bad file from inside the box's own verbs, so this stays `cluster/unclassified`.

## Symptom (Effect)

The test `find_on_a_box_that_holds_a_file_that_is_not_utf8_is_not_shown` (`src/cli/boxes/read.rs:1597`) writes a box with an entry whose body holds the bytes `\xff\xfe` and asserts:

```
assert_eq!(out.code, 2, "{out:?}");
assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
assert!(out.stdout.contains("2026-11-05-bad.md"), "{out:?}");
```

## Reproduction

`scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(find_on_a_box_that_holds_a_file_that_is_not_utf8_is_not_shown)'`. By hand: put a file with the bytes `\xff\xfe` in the body of one entry of any box, then run `codescout box <key> list`. Read on branch `feat/box-core-part-1-20261121`, rebased on `experiments` at `4b27398d5`.

## Environment

Linux, Rust, `cargo nextest` with `--no-default-features`.

## Root cause

- `read_docs` (`src/librarian/lifecycle/collection.rs:166`) returns `CollectionLoadError::Unreadable` for any failed read except `NotFound`. Its doc comment: "Any other failed read is an error, not a skip: a collection read without one of its files would be a wrong one."
- `load_collection` (`src/librarian/lifecycle/collection.rs:99`) reaches it through `load_collection_dir`, so the error leaves the loader.
- `list`, `show` and `find` call `load_collection` first (`src/cli/boxes/read.rs`); `check::findings` does the same (`src/cli/boxes/check.rs:50`, `load_collection(root, key)?`). One bad file therefore blocks all four.

Measured 2026-11-21: the gate run on `feat/box-core-part-1-20261121` passed the test above, so the refusal for `find` is real; `list`, `show` and `check` are inferred from the shared loader and not run.

## Evidence

The `find` code and its tests state the consequence: a "file not read" count in the scope line of `find` can only come from a file that changed after the box was loaded (`src/cli/boxes/read.rs:1565`), because the loader refused the box before.

## Hypotheses tried

1. **Hypothesis:** the unreadable file is reported by `check`. **Test:** read `src/cli/boxes/check.rs:50`. **Verdict:** rejected, `check` loads the box through the same loader and propagates the error. **Evidence link:** Root cause, third bullet.

## Fix

Option B, as decided by the operator on 2026-11-21. `load_collection_lenient` and `load_collection_dir_lenient` (`src/librarian/lifecycle/collection.rs`) share one private loader with `load_collection` and `load_collection_dir`; the strict pair is unchanged and is still what every writer calls (`doc create`, `lifecycle_update`, `run_verb`, `commit`, `trackers`). In lenient mode an entry file that cannot be read goes into the tree with empty text and into the new `LoadedCollection.unread` (`{rel_path, reason}`); the loader drops the missing-fields tree problem that the empty text causes. An unreadable readme, a nested readme, or a folder that cannot be listed still fails the load.

`list`, `show`, `find`, `check`, the open view, the root view and the hot view read the box through the lenient loader and name each unread file with its reason: `N file(s) not read` with one `<path>: <reason>` line each, a JSON key `unread: [{path, reason}]`, and for `check` a finding (exit 1). `show` of the unread file's own entry says the file cannot be read and why; a name that ties two readable entries keeps its tie refusal.

## Tests added

- `src/librarian/lifecycle/collection/tests.rs`: strict still refuses an unreadable entry file; lenient reads the rest and names the file; an unreadable readme and an unreadable nested readme still refuse; an entry below a nested readme is unread and a `NestedCollection` problem; a really invalid entry keeps its problem beside an unread one; with all files readable, lenient equals strict.
- `src/cli/boxes/read.rs`: `list`, `show` and `find` on a box with an unread file (footer, JSON, the tie, the singular and plural), the rewritten `find_on_a_box_that_holds_a_file_that_is_not_utf8_reads_the_rest_and_names_the_file`.
- `src/cli/boxes/check.rs`, `open.rs`, `src/cli/hot_view.rs`: the finding and exit 1, the open view line once, the root row, the hot view footer with a line separator in the path.
- `tests/cli_box.rs`: one end-to-end test through the binary: `list` exits 0 and names the file, `check` exits 1 and names it, `show` of a good entry works, and `codescout call doc create` into the collection still refuses and writes nothing (the whole-branch reviewer ran the same call with and without the bad file and saw the refusal and the create).

The merged tree passes `./scripts/gate.sh` (Python, fmt, clippy, lean and default lanes exit 0).

## Workarounds

Re-encode or remove the file that the refusal names, then run the verb again.

## Resume

None. Fixed; archive this file once the fix is verified on `experiments`. One reader still loads strictly: `doc(action="get")` of a collection readme (`src/librarian/tools/get_table.rs`); it is filed as its own bug.


## Fix provenance

- **SHA:** `0a1016e49` (`experiments`)
- **patch-id:** `15530e4afaf37e5a6896f3571c2c229055f65ad5`
- **SHA:** `d964795a8` (`experiments`)
- **patch-id:** `48a717d3d82888f6b702947cf9fad3d83e733736`
- **SHA:** `274b4e67e` (`experiments`)
- **patch-id:** `37b8fedba75154705faa659f58ae425ebba087be`
- **SHA:** `63b33cb69` (`experiments`)
- **patch-id:** `d1785b7b728e1961f19da4faca3879b70a216145`
- **SHA:** `da14e0503` (`experiments`)
- **patch-id:** `e128a481946c74e760e18c24c3ac6c4c3cbeb8ab`
- **SHA:** `1b4c173f7` (`experiments`)
- **patch-id:** `5d3c753e21cf296393f5a8c9495b71215196022e`

## References

- `src/librarian/lifecycle/collection.rs`, `src/cli/boxes/check.rs`, `src/cli/boxes/read.rs`
- `docs/superpowers/plans/2026-11-21-box-core-part-1-reads-and-card.md`, Task 4
