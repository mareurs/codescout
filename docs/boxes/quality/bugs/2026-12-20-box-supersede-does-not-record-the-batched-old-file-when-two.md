---
kind: entry
status: fixed
title: 'box supersede does not record the batched old file when two boxes have a collection of the same name: the file stays on the commit line'
closed: 2026-12-21
created: 2026-12-20
entry_kind: bug
log:
- '2026-12-20 open created codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
- '2026-12-21 open -> landed codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
- '2026-12-21 landed -> fixed codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: low
status_since: 2026-12-21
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

## Landed

Fixed in `715bc7ff3` (merged as `a13e3f08e`, not pushed, not gated, in no build). `resolve_olds` (`src/memory/intent/decisions.rs`) now keys the closed decision by `lookup_key_of`: the bare collection name when `collection::resolve` reads it back to the same address, else the full address (`j/c`). A unique name keeps the bare key, so existing records and messages do not change. Test `a_supersede_of_a_batched_old_whose_collection_name_two_boxes_share_records_it` (`src/cli/boxes/write.rs`): RED (2 answer lines, the commit line named the old file), GREEN with the fix, RED again when `lookup_key_of` returns the bare name. 96 tests passed on the branch (`supersede`, `reaffirm`, `decisions::`); `FakeDoor::file_of` now also looks in `j/c`.

Left before `fixed`: replay the five layouts of the table on a build that contains `a13e3f08e` (`knowledge/adr`+`lab/adr` and `k/c`+`j/c` are the two that failed). The merged tree was not run as a whole: the merge took a peer change to `src/cli/boxes/write.rs` (`0549be1e6`, `add` args) that does not touch supersede. The closed decision's `close_commands` and the `closed[].collection` field of `--json` now carry the full address in the ambiguous case only.

## Closed

Replayed 2026-12-21 on target/release/codescout built 15:21 from a tree containing a13e3f08e (merge of 715bc7ff3, committed 15:10), in throwaway repositories under ~/.cache, with the layouts of the table (new box, old box batched). All five print the git line with the new file only and then `recorded for `codescout box flush`: <old file>`: k/c + j/d, k/k + lab/adr, knowledge/adr + j/j, and the two that failed on the e963dc7d9 build, knowledge/adr + lab/adr and k/c + j/c. `box flush` in knowledge/adr + lab/adr then committed the old file (`committed 1 entries in lab/adr`) and the old decision reads `status: superseded`. Fix: lookup_key_of in src/memory/intent/decisions.rs; test a_supersede_of_a_batched_old_whose_collection_name_two_boxes_share_records_it (RED, GREEN, mutation caught). Residual: the full gate has not run on the merged tree; `close_commands` and `closed[].collection` of `--json` print the full address in the ambiguous case only.
