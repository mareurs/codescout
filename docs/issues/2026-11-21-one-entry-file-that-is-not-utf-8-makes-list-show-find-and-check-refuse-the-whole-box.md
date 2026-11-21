---
status: open
opened: 2026-11-21
closed:
severity: low
owner: marius
related: []
tags:
- cluster/unclassified
- box
- cli
- librarian
kind: bug
unverified: 'check refusing the same box is read from src/cli/boxes/check.rs:50, not run; list and show are read from the shared loader, only find is pinned by a test'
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

Decision needed, not implemented. Option A: keep the refusal for `list`, `show` and `find`, and give `check` a lenient load that reports each unreadable file as a finding. Option B: a lenient load for every read verb that skips the file and counts it in the footer, as `find` already counts files it could not read (`1 file not read`). A has the smaller blast radius; B keeps the box usable. Status stays `open`.

## Tests added

N/A: not fixed yet. The refusal itself is pinned by the test named in Symptom.

## Workarounds

Re-encode or remove the file that the refusal names, then run the verb again.

## Resume

Decide between option A and option B. For either, add a lenient reader next to `read_docs` in `src/librarian/lifecycle/collection.rs` and a test that a box with one non-UTF-8 entry still answers `check`.

## References

- `src/librarian/lifecycle/collection.rs`, `src/cli/boxes/check.rs`, `src/cli/boxes/read.rs`
- `docs/superpowers/plans/2026-11-21-box-core-part-1-reads-and-card.md`, Task 4
