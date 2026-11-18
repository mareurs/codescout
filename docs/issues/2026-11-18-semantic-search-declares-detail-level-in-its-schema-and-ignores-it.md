---
id: '24a2bb8625465b90'
kind: bug
status: open
title: 'BUG: semantic_search declares `detail_level` in its input schema and ignores it'
owners:
- marius
tags:
- cluster/accepted-parameter-silently-dropped
- semantic_search
opened: 2026-11-18
severity: low
unverified: No client-side layer (a hook or the companion plugin) was read. The cause rests on a grep of src/tools, the source of SemanticSearch::call and two live calls.
---

# BUG: semantic_search declares `detail_level` in its input schema and ignores it

## Summary

`SemanticSearch::input_schema` declares `detail_level` ("'full' for complete chunks (default: compact)"). `call` does not use it, so passing `detail_level="full"` returns the same response as the default. Found while closing the sibling bug about `offset` (`docs/issues/archive/2026-11-18-semantic-search-declares-offset-in-its-schema-and-never-reads-it.md`).

## Class fit

`accepted-parameter-silently-dropped` (`docs/trackers/issue-clusters/IC-15-accepted-parameter-silently-dropped.md`): the call succeeds, the parameter is accepted, and it changes nothing.

## Symptom (Effect)

Server build `462c53195`, 2026-11-18, same query and `limit=1`, only `detail_level` differs:

```
semantic_search(query="refuse zero bound limit", limit=1, detail_level="full")
semantic_search(query="refuse zero bound limit", limit=1, detail_level="exploring")
```

Both returned the same result (`src/tools/tree.rs:1098-1114`) with the same fields, the full chunk in `content`, and the same `truncated_hint` and `score_note`.

## Reproduction

2/2 on `462c53195`, one pair of calls.

## Environment

Linux, Claude Code, server build `462c53195`, hybrid Qdrant stack.

## Root cause

Established by reading and by the two live calls:

- `src/tools/semantic/semantic_search.rs` mentions `detail_level` once, in the schema.
- `call` builds `OutputGuard::from_input(&input)`, which maps `detail_level="full"` to `OutputMode::Focused` (`src/tools/output.rs`). `call` binds it to `_guard` and never uses it.
- `grep detail_level` over `src/tools/core` finds nothing, so no generic layer reads it either.
- The default response already holds the whole chunk in `content`, so there is nothing a "full" mode could add.

## Evidence

- The two calls above, 2026-11-18.
- The same schema text appears on `symbols`, `references` and `tree` (`'full' for bodies (default: compact)`); those tools were not checked here.

## Hypotheses tried

None.

## Fix

Not fixed. Two options: remove `detail_level` from the schema and refuse it by name with a hint, or give it a meaning (for example a shorter `content` in the default mode). The first is the smaller change; the second needs a look at what a caller of `semantic_search` loses when `content` is cut.

## Tests added

N/A. Not fixed, so there is no regression test yet.

## Workarounds

Ignore `detail_level` on `semantic_search`: the response is always the full chunk.

## Resume

Decide remove-versus-give-it-a-meaning. Then add a test that every property in `input_schema` is read by `call` or refused by name: it catches the whole class for this tool. Check `symbols`, `references` and `tree` for the same schema text with the same effect.

## References

- Sibling bug about `offset`: `docs/issues/archive/2026-11-18-semantic-search-declares-offset-in-its-schema-and-never-reads-it.md`.
- Class: `docs/trackers/issue-clusters/IC-15-accepted-parameter-silently-dropped.md`.
