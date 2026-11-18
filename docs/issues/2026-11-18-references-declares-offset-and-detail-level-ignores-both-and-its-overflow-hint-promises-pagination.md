---
id: '75fdb3fb2640a287'
kind: bug
status: open
title: 'BUG: references declares offset and detail_level in its schema, ignores both, and its overflow hint promises pagination with them'
owners:
- marius
tags:
- cluster/accepted-parameter-silently-dropped
- references
- albert-feedback
opened: 2026-11-18
severity: medium
unverified: The detail_level half and the limit default rest on reading OutputGuard::from_input and References::call_with_settle. No pair of live calls with and without detail_level was run, and no live call without limit was run on this build.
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

Not fixed.

## Tests added

N/A. Not fixed, so there is no regression test yet.

## Workarounds

Raise `limit`; it is honoured. There is no way to read results past the first `limit` of the round-robin order.

## Resume

Make `offset` real: a page is the slice `[offset, offset + limit)` of the round-robin order that `cap_grouped` already uses, so page 0 equals today's result. Refuse a present `offset` that is not a non-negative integer. Put `next_offset` in `overflow` and word the hint from it. Decide `detail_level`: remove it from the schema and refuse it by name, as `semantic_search` does, because `references` has no second mode. Correct the `limit` default in the schema to 200. Then render the overflow line at the head of the summary, and `(n of T)` per file group (Albert A-017 item 1).

## References

- Albert's finding A-017: ledger entry `docs/trackers/ledgers/albert-feedback/2026-11-17-response-shape-and-size-eight-small-ergonomics-items-summary.md`; bug `docs/issues/2026-11-17-response-shape-batch-references-summary-memory-recall-and-collection-create-guide.md`.
- Class: `docs/trackers/issue-clusters/IC-15-accepted-parameter-silently-dropped.md`.
