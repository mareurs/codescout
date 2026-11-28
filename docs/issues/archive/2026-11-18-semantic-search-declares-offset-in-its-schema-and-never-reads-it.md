---
id: 5009b7e6b3673fc2
kind: bug
status: fixed
title: 'BUG: semantic_search declares `offset` in its input schema and never reads it'
owners:
- marius
tags:
- cluster/accepted-parameter-silently-dropped
- semantic_search
closed: 2026-11-18
opened: 2026-11-18
severity: medium
---

# BUG: semantic_search declares `offset` in its input schema and never reads it

## Summary

`semantic_search` lists `offset` ("Pagination offset") among its input properties, accepts any value for it, and returns the same page whatever the value is. A caller that pages with `offset` gets page one again and cannot tell. Found 2026-11-18 while reading the tool to fix Albert's finding A-014 (`limit`); not part of that finding.

## Class fit

The trait of `accepted-parameter-silently-dropped` that this bug shows: the parameter is declared in the schema, nothing rejects it, the call succeeds, and the value has no effect. It differs from the class's other members in where it is lost. Here the value is not read and then discarded by a downstream path: `call` never reads it, and the search options struct has no field for it, so it is dropped at the boundary itself while the schema documents it.

## Symptom (Effect)

Server build `f5f6dc19b`, 2026-11-18, same query and `limit=3`, only `offset` differs:

```
semantic_search(query="refuse zero bound limit", limit=3, offset=0)
semantic_search(query="refuse zero bound limit", limit=3, offset=3)
```

Both returned the same three results in the same order (`src/tools/tree.rs:1098-1114`, `src/tools/symbol/symbols.rs:242-257`, `src/tools/tree.rs:1094-1097`), both with `"truncated": true`.

## Reproduction

2/2 on build `f5f6dc19b`: the two calls above, run once each, one after the other. Not repeated on another build or another backend.

## Environment

Linux, Claude Code, server build `f5f6dc19b`, embedder `CodeRankEmbed` over a remote HTTP stack.

## Root cause

`SemanticSearch::call` read `limit` and discarded `offset`. `OutputGuard::from_input` does parse `offset` (test `from_input_parses_offset_limit` in `src/tools/output.rs`), but `call` binds the result to `_guard` and never uses it, so the parsed value had no path to the query. `retrieval::search::SearchOpts` has no offset field, and no backend (`QdrantWrap::hybrid_query`, `SqliteVecCodeStore::query`, the in-memory store) takes one.

## Evidence

- The two calls above, 2026-11-18.
- `bug-fix-session-log` [[bug-fix-session-log:F-241]]: how this was found, and why the `limit_note` of the A-014 fix does not mention `offset`.

## Hypotheses tried

None beyond the reading above.

## Fix

Read it. `src/tools/semantic/offset.rs`: `resolve_offset` reads `offset` (absent or null is 0) and refuses a value that is present and not a non-negative integer. It also refuses a window `offset + limit` above `MAX_WINDOW` (500). `call` asks the backend for the first `offset + limit` hits (`SearchOpts.limit` and `overfetch` are sized from the window), and `skip_offset` drops the first `offset` of them. A page is the slice `[offset, offset + limit)` of one ranking, on every backend.

The maximum is derived from SQLite, which answers a query for `k` neighbours only for `k <= 4096`. The tool asks it for `window * 2 * 4`: the caller's overfetch of 2, and the 4 that `SqliteVecCodeStore::query` adds when a language is excluded (the default). A window of 500 asks for 4000.

## Fix provenance

- **SHA:** `8fd2213b8` (`experiments`)
- **patch-id:** `9844147d742b`
- **SHA:** `462c53195` (`experiments`)
- **patch-id:** `0c7f6dc497d0`

The second commit shortens the `offset` schema description, which the first made too long for `tool_surface_under_budget`.

## Tests added

`src/tools/semantic/offset.rs`: 14 unit tests (absent, null, 0, 20, "20" as a string; a window of exactly 500 accepted and one of 501 refused naming 500; a negative, a non-numeric and a fractional offset refused; `skip_offset` drops the first hits and keeps the order, 0 changes nothing, an offset past the end and one equal to the length leave no hits). `src/tools/semantic/tests/offset_wiring.rs`: through `SemanticSearch::call`, a window past 500 and a negative offset are refused before any search.

Not covered by a test: that `call` drops the first `offset` hits of the ranking, which needs a populated retrieval stack.

## Workarounds

None for paging. Narrow the query, or raise `limit` up to the maximum.

## Resume

Done. Verified live on a server built from `462c53195` (2026-11-18), query "refuse zero bound limit": `limit=3` with `offset=0` and with `offset=3` return two different sets, and `limit=6` returns exactly those two sets in order. `limit=100` with `offset=401` is refused with "offset 401 with limit 100 reaches past result 500". `offset=-1` is refused with "offset must be a non-negative integer".

Not done: the test the first version of this file asked for, that every property in `input_schema` is read by `call` or refused by name. While closing this bug, `detail_level` turned out to be the same case on this tool (accepted, parsed into `_guard`, no effect on the output); it is filed as its own bug.

## References

- Sibling finding about `limit`: `docs/issues/archive/2026-11-17-semantic-search-limit-has-no-clamp-or-refusal-and-results-carry-no-score.md` (Albert A-014).
- Class: `docs/trackers/issue-clusters/IC-15-accepted-parameter-silently-dropped.md`.
