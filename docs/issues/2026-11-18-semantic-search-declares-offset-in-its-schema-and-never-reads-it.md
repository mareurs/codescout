---
id: '485fe210d76928e6'
kind: bug
status: open
title: 'BUG: semantic_search declares `offset` in its input schema and never reads it'
owners:
- marius
tags:
- cluster/accepted-parameter-silently-dropped
- semantic_search
opened: 2026-11-18
severity: medium
unverified: The cause is established from a grep, the SearchOpts fields and two live calls. Whether OutputGuard::from_input parses offset was not read.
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

Established by reading, not yet by a fix:

- `SemanticSearch::input_schema` declares `"offset": { "type": "integer", "description": "Pagination offset" }` (`src/tools/semantic/semantic_search.rs`, line 640).
- `grep offset` over that file finds only that line. `call` does not read it.
- `retrieval::search::SearchOpts`, which `call` builds from the input, lists `limit`, `overfetch`, `rerank`, `exclude_languages` and `exclude_paths` in its `Default` impl. It has no offset field.

Not established: `call` also builds `OutputGuard::from_input(&input)` and binds it to `_guard`, which is never used afterwards. Whether that constructor parses `offset` was not read. The two live calls show no effect either way.

## Evidence

- The two calls above, 2026-11-18.
- `bug-fix-session-log` F-241: how this was found, and why the `limit_note` of the A-014 fix does not mention `offset`.

## Hypotheses tried

None beyond the reading above.

## Fix

Not fixed. Two honest options: read `offset` and pass it to the retrieval query, or remove it from the schema and refuse it with a hint. Choosing between them needs a look at whether the Qdrant query path can skip results cheaply.

## Tests added

N/A. Not fixed, so there is no regression test yet.

## Workarounds

None for paging. Narrow the query, or raise `limit` up to the maximum.

## Resume

Decide read-versus-remove, then add a test that every property in `input_schema` is read by `call` (or refused by name). That test catches the whole class for this tool, not only `offset`.

## References

- Sibling finding about `limit`: `docs/issues/archive/2026-11-17-semantic-search-limit-has-no-clamp-or-refusal-and-results-carry-no-score.md` (Albert A-014).
- Class: `docs/trackers/issue-clusters/IC-15-accepted-parameter-silently-dropped.md`.
