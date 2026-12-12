---
kind: entry
status: mitigated
title: 'E7a minors: the include_str! scanner walks the disk, two doc comments are stale, the cold scan costs 208 ms'
anchors:
- src/librarian/code_refs.rs#collect_include_str_paths sha256:a0da89495d45df86dad79c4653c47a947470357b38c3fbba7dadd1baf8e4ff57
closed: 2026-12-12
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-06 open confirmed codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-12 open -> mitigated codescout:d7cca660-9861-4701-9bfc-0c2b4c86c600'
severity: low
status_since: 2026-12-12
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

Plan E7c-1 removed the old `event_create` arm and its outdated comments. It also removed `a_document_that_is_not_single_writer_keeps_its_file_and_stays_fresh`, the old fixture with the trivial freshness assertion (items 2 and 4).

On 2026-12-11, a dispatcher test reproduced `event_create` refusing a note because an ignored Rust file named the document in `include_str!`. The live scan now selects Rust sources from the checkout's Git index and reads their working-tree text. The cache includes the staged Rust source paths and blob IDs as well as `HEAD`. An unstaged edit alone does not invalidate a warm cache.

Both new regressions pass in both Rust configurations in `./scripts/gate.sh --check`. One checks that ignored and untracked sources leave `event_create` free to write the note. The other checks staging and unstaging without changing `HEAD` and checks that the scan reads the working-tree text. The existing test still verifies the refusal for an include in a tracked file.

The packaging test has its separate parser. The cold scan cost in item 3 has not been remeasured.

- **SHA:** `5938e6296cd600fcb893122a846bf2f8fa6c9423` (`experiments`)
- **patch-id:** `18ef8f449f03b6317fa85e4d69958b3d0eb43d22`

## Reaffirmed

2026-12-06: Item 1 still holds: `code_refs.rs` moved to `src/librarian/code_refs.rs` on branch e8-6 (`79c3eb287`), and `collect_include_str_paths` still walks the disk with `std::fs::read_dir`. The anchor follows the move. Item 3 was not re-measured.

## Closed

Items 1, 2 and 4 fixed: 5938e6296 selects include sources from the Git index (collect_include_str_paths in src/librarian/code_refs.rs is now only the fallback when there is no readable index); E7c-1 removed the stale comments and the trivial-fixture test. Item 3 (cold include_str! scan, about 208 ms, measured 2026-11-25 in the E7a review) was not re-measured; the Fix section allows accepting that cost. The packaging test tests/packaged_includes.rs still keeps its own parser. Re-open if the cold scan is measured and found to matter.
