---
kind: entry
status: open
title: 'box supersede does not record the batched old file when two boxes have a collection of the same name: the file stays on the commit line'
created: 2026-12-20
entry_kind: bug
log:
- '2026-12-20 open created codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: low
status_since: 2026-12-20
unverified: Cause read from the code (hint_target returns the bare collection name; Reach::of loads it with load_collection_lenient), not run under a debugger; the symptom reproduces on the installed build of e963dc7d9.
---

## Summary

`codescout box <new-box> supersede <old>` records the closed old decision for `codescout box flush` (and prints `recorded for `codescout box flush`: <path>`) only when the bare name of the old entry's collection is unique in the repository. When two boxes have a collection of the same name, the old file stays on the printed `git commit` line and is not recorded. Nothing is lost: the line names the file. It is the shape fixed in `bc77c7092`, missed for this case.

## Reproduction

Run 2026-12-21 on the installed build of `e963dc7d9`, in throwaway repositories (`codescout box new adr <box>/<coll>`, the old box edited to `commit: batched`, one decision added and flushed, then `codescout box <new> supersede <old-key> --title T --text body -`):

| new box | old box (batched) | second output line |
|---|---|---|
| `k/c` | `j/d` | `recorded for `codescout box flush`: docs/boxes/j/d/...` |
| `k/k` | `lab/adr` | recorded |
| `knowledge/adr` | `j/j` | recorded |
| `knowledge/adr` | `lab/adr` | none: the `git add` line names both files |
| `k/c` | `j/c` | none: the `git add` line names both files |

## Root cause (read, not run under a debugger)

`supersede_reach` (`src/memory/intent/decisions.rs:270`) returns `(o.box_key, o.rel_path)` where `box_key` is `placement.address.hint_target()` (decisions.rs:233). For a collection with one path segment that is the bare collection name (`src/librarian/lifecycle/address.rs:91-97`). `Reach::of` (`src/cli/boxes/write.rs:2205`) loads it with `load_collection_lenient(root, b)`; a bare name held by two collections does not resolve to the batched one, so `reach.plans` lacks the box and `land_decision` pushes the file to `left` (the `(false, _)` arm).

## Fix

Give `supersede_reach` the full box address of the old entry, not `hint_target()`, or resolve a bare name through the address of the entry's own path. Test: two boxes whose collections share a name, the old one batched; assert the second output line and the record.
