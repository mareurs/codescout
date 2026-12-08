---
kind: entry
status: open
title: 'E7a minors: the include_str! scanner walks the disk, two doc comments are stale, the cold scan costs 208 ms'
anchors:
- src/librarian/code_refs.rs#collect_include_str_paths sha256:a0da89495d45df86dad79c4653c47a947470357b38c3fbba7dadd1baf8e4ff57
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-06 open confirmed codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
severity: low
status_since: 2026-12-06
---

## Summary
Four small defects left by plan E7a (cutover to D12), parked at the end of the branch. None changes a result today. Found by the task and final reviews; the SDD ledger that held them is deleted.

## Symptom
1. `collect_include_str_paths` (`src/librarian/cutover/code_refs.rs:249`) walks the disk, not the git index. An untracked or ignored `*.rs` file that holds an `include_str!` literal makes a markdown file count as read by code. The parser it feeds (`include_str_paths`, line 302) repeats the one in `tests/packaged_includes.rs`.
2. Two doc comments describe the old rule. `src/librarian/tools/event_create_derived.rs:327-329` says the derived arm applies the rules "as the old arm applies them (`single_writer_target`)"; the derived arm applies R3 (every non-ledger document is an event home). `src/librarian/tools/event_create.rs:421-423` still reads as the general rule, but `single_writer_target` is the contained old arm that E7c removes.
3. `codescout doc event create` pays the cold `include_str!` scan on each call (about 208 ms measured in the E7a review; warm 0.4 ms; the cache is per root and HEAD, in process).
4. The test `a_document_that_is_not_single_writer_keeps_its_file_and_stays_fresh` (`src/librarian/tools/event_create.rs:1538`) has a nearly trivial freshness assertion: its fixture row has `file_mtime = 0`, so the check would pass with or without the contained arm.

## Root cause
Each item is a choice made to finish E7a: disk walk for speed of writing, comments not revisited after the round-4 containment, a process-local cache, a fixture shortcut.

## Fix
Not done. Use `read_door` over the git index for the walk and call one shared parser (1). Rewrite both comments (2). Persist the scan result per HEAD or accept the cost (3). Give the fixture a real `file_mtime` (4).

## Resume
All four go away or change in E7c, when the old arm and its contained condition are removed. Re-check them then.

## Now

Plan E7c-1 (branch `feat/e7b2-params-refusal-20261125`) removed the contained old arm of `event_create`. Checked against the code on that branch (2026-11-26).

Settled: item 2 (neither comment exists: `event_create_derived.rs` and `event_create.rs` hold no `old arm` or `single_writer_target` text) and item 4 (`a_document_that_is_not_single_writer_keeps_its_file_and_stays_fresh` is deleted with the arm).

Left: item 1 (`collect_include_str_paths`, `src/librarian/cutover/code_refs.rs:249`, still walks the disk, and its parser is still repeated in `tests/packaged_includes.rs`) and item 3 (the cold `include_str!` scan on each `codescout doc event create`; not re-measured).

## Reaffirmed

2026-12-06: Item 1 still holds: `code_refs.rs` moved to `src/librarian/code_refs.rs` on branch e8-6 (`79c3eb287`), and `collect_include_str_paths` still walks the disk with `std::fs::read_dir`. The anchor follows the move. Item 3 was not re-measured.
