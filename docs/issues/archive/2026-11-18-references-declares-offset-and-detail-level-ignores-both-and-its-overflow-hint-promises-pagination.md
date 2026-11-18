---
id: 835b8672bdf8e0c3
kind: bug
status: fixed
title: 'BUG: references declares offset and detail_level in its schema, ignores both, and its overflow hint promises pagination with them'
owners:
- marius
tags:
- cluster/accepted-parameter-silently-dropped
- references
- albert-feedback
closed: 2026-11-18
opened: 2026-11-18
severity: medium
unverified: 'CLEARED 2026-11-18. Was: the detail_level half and the limit default rested on reading OutputGuard::from_input and References::call_with_settle. Live calls on build 87ac8a9e5 show that detail_level is refused and that a call with no limit says showing 200 of 389.'
---

# BUG: references declares offset and detail_level in its schema, ignores both, and its overflow hint promises pagination with them

## Summary

`References::input_schema` declares `offset` ("Pagination offset"), `detail_level` ("'full' for bodies (default: compact)") and `limit` ("Max results (default 50)"). `call_with_settle` reads only `limit`, through `OutputGuard::max_results`. `offset` and `detail_level` change nothing. When the result is capped, the JSON `overflow.hint` says "Use detail_level='full' with offset/limit to paginate", which is false for two of the three names. Found 2026-11-18 while reading `references` to fix Albert's finding A-017 item 1 (the summary shows the shown subset as the count).

## Class fit

`accepted-parameter-silently-dropped` (`docs/trackers/issue-clusters/IC-15-accepted-parameter-silently-dropped.md`): the parameter is declared, nothing refuses it, the call succeeds, and the value has no effect. It differs from the `semantic_search` members of the class in one way: here the tool also prints advice that names the dropped parameters as the way to get more results.

## Symptom (Effect)

Server build `6ddae3902`, 2026-11-18, same symbol and `limit=3`, only `offset` differs:

```
references(symbol="LibrarianRecoverableError", path="src/librarian/tools/mod.rs", limit=3, offset=0)
references(symbol="LibrarianRecoverableError", path="src/librarian/tools/mod.rs", limit=3, offset=3)
```

Both returned the same three references (`src/librarian/catalog/augmentation.rs:9`, `src/librarian/tools/append_entry.rs:1`, `src/librarian/tools/event_create.rs:6`) under the header `389 references in 46 files`. The text does not say that three of 389 are shown.

## Reproduction

2/2 on build `6ddae3902`: the pair above, run once each after a cold-start timeout of the first attempt. Not run on another build.

## Environment

Linux, Claude Code, server build `6ddae3902`, rust-analyzer.

## Root cause

Established by reading `src/tools/symbol/references.rs`, `src/tools/output.rs` and `src/tools/file_group.rs`:

- `call_with_settle` builds `OutputGuard::from_input(&input)` and uses `guard.max_results` as the budget for `cap_grouped(locations, budget)`. Nothing reads `guard.offset` or `guard.mode`.
- `OutputGuard::from_input` sets `max_results` to `limit` when `limit` is given and to 200 otherwise. It does not depend on `detail_level`. Only `OutputGuard::cap_items` and `cap_files` apply `offset`, and only in Focused mode; `references` calls neither.
- `cap_grouped` takes no offset. It keeps the first `budget` items of a round-robin order across files.
- The schema default "default 50" does not match the 200 that is used when no `limit` is given.
- `References::format_compact` never calls `overflow_head`, so the `overflow` object, with its hint, reaches the caller only in the JSON.

## Evidence

- The two calls above, 2026-11-18.
- Albert's finding A-017 item 1: the buffered JSON ends with `"shown": 200, "total": 373` and the pagination hint, and the summary says neither.
- Sibling bugs of the same class on `semantic_search`: `docs/issues/archive/2026-11-18-semantic-search-declares-offset-in-its-schema-and-never-reads-it.md` and `docs/issues/archive/2026-11-18-semantic-search-declares-detail-level-in-its-schema-and-ignores-it.md`.

## Hypotheses tried

None beyond the reading above.

## Fix

`offset` is real and `detail_level` is refused.

- `src/tools/file_page.rs`: `page_grouped` cuts the page `[offset, offset + limit)` out of the round-robin order across files that `cap_grouped` uses. Page 0 equals the old result and the pages partition it. It also returns the item count of every file before paging.
- `src/tools/symbol/references_page.rs`: `resolve_offset` (absent or null is 0; a present negative or non-integer value is refused), `refuse_detail_level` (refused by name, recoverable, before any language-server call), `stamp_file_totals`, and `page_overflow` (`shown`, `total`, `offset`, `next_offset`, and a hint that names the offset that works).
- `References::call_with_settle` refuses an offset at or past the last reference ("offset 5000 is past the last reference (389 found)"), so a symbol that has references never answers "0 references".
- `FileGroup` gained `total: Option<usize>`, read from the group JSON. `render_grouped` writes `(7 of 49)` when it exceeds the shown count.
- `References::format_compact` puts `overflow_head` under the count line and below any warning.
- The schema lost `detail_level`. `limit` says default 200 and `offset` points to `overflow.next_offset`.
- `docs/manual/src/tools/symbol-navigation.md` shows pagination with `offset` and `limit`.

## Fix provenance

- **SHA:** `02a1cdd48` (`experiments`)
- **patch-id:** `3a82b1300055`
- **SHA:** `5f81a5cd1` (`experiments`)
- **patch-id:** `6819d1a4f2c8`

The second commit corrects the manual example that the gate (`tests/doc_tool_refs.rs`) refused. Both commits were first made as `e362edd66` and `7ac4c1f0e` on `fix/references-page` and rebased onto `experiments` before the fast-forward; the patch-ids are the same before and after.

## Tests added

- `src/tools/file_page.rs`: 5 tests (page 0 equals `cap_grouped`; a page is the next slice of the round-robin order; the pages partition the result; an offset past the end is empty and keeps the totals; per-file totals).
- `src/tools/symbol/references_page.rs`: 11 unit tests (offset absent, null, valid, invalid; `detail_level` absent, null, refused; `total` stamped on a cut group only; the overflow object for the whole result, a first, a middle and a last page).
- `src/tools/file_group_totals_tests.rs`: 5 tests (`total` read from the JSON; a non-number ignored; `(2 of 5)` written; no `of` when the total does not exceed the shown count).
- `src/tools/symbol/references_page_tests.rs`: 9 tests through `References::call_with_settle` with a scripted language server: disjoint pages, an offset past the end refused, a negative offset and `detail_level` refused before any server call, `next_offset` in `overflow`, no overflow for a result that fits, `total` on a cut group, the compact summary (count line, overflow line, `(1 of 4)`), and the order of the warning and the overflow line.

RED first: 21 of 30 failed on stubs, all by assertion. The 9 that passed were boundary guards (page 0 equals `cap_grouped`, absent and null inputs, a result that fits).

The gate found one more drift: `tests/doc_tool_refs.rs` refused the manual's `references` example that passed `detail_level`. Fixed in the second commit.

Not covered by a test: that `grep` and `symbols` still render as before through the changed `FileGroup`. Their existing tests pass in the gate (11591 and 11689 tests).

## Workarounds

None needed after the fix. Before it: raise `limit`; there was no way to read past the first `limit` results.

## Resume

Done. Verified live on a server built from `87ac8a9e5` (2026-11-18), `references(symbol="LibrarianRecoverableError", path="src/librarian/tools/mod.rs")`:

- `limit=3`, `offset=0`: `389 references in 46 files`, then `showing 3 of 389 — offset 0; pass offset=3 for the next page, or raise `limit``, with the groups `(1 of 48)`, `(1 of 24)`, `(1 of 25)`.
- `limit=3`, `offset=3`: three other files (`dual_write.rs`, `augment.rs`, `doctor.rs`) and `pass offset=6`.
- No `limit`: `showing 200 of 389 — offset 0; pass offset=200`, groups `(7 of 48)`, `(7 of 24)`.
- `detail_level="full"`: refused with "'detail_level' is not a parameter of references".
- `offset=5000`: refused with "offset 5000 is past the last reference (389 found)".

This closes item 1 of Albert's finding A-017 (`docs/issues/2026-11-17-response-shape-batch-references-summary-memory-recall-and-collection-create-guide.md`). Items 2 to 4 of that bug stay open.

Not done: `grep` renders its groups through the same `render_grouped` and still labels a group with its shown share only. It tallies the files before the cap for its narrowing hint (`precap_top`) but does not put the tally in its group JSON. Not checked live.

## References

- Albert's finding A-017: ledger entry `docs/trackers/ledgers/albert-feedback/2026-11-17-response-shape-and-size-eight-small-ergonomics-items-summary.md`; bug `docs/issues/2026-11-17-response-shape-batch-references-summary-memory-recall-and-collection-create-guide.md`.
- Class: `docs/trackers/issue-clusters/IC-15-accepted-parameter-silently-dropped.md`.
