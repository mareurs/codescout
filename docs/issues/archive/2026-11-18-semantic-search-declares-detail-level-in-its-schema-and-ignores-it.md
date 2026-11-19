---
id: dfe3f6aafed6449d
kind: bug
status: fixed
title: 'BUG: semantic_search declares `detail_level` in its input schema and ignores it'
owners:
- marius
tags:
- cluster/accepted-parameter-silently-dropped
- semantic_search
closed: 2026-11-18
opened: 2026-11-18
severity: low
unverified: 'CLEARED 2026-11-18. Was: no client-side layer (a hook or the companion plugin) was read, so the cause rested on a grep of src/tools, the source of SemanticSearch::call and two live calls. A live call on build 6ddae3902 reached the server and was refused there.'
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

Refuse it by name and stop declaring it. `src/tools/semantic/detail_level.rs`: `refuse_detail_level` returns a recoverable error when `detail_level` is present and not `null`, whatever its value. The message names the key and the value ("'detail_level' is not a parameter of semantic_search — 'full' was not applied"). The hint says that the tool has one output shape (the whole chunk in `content`) and points to `limit` and `offset`. `call` runs it right after the `query` check, before `limit` and `offset`. `input_schema` no longer lists `detail_level`, and `call` no longer builds the unused `OutputGuard`. `docs/manual/src/concepts/output-modes.md` moved `semantic_search` from the tools that have two modes to the tools with fixed output.

The other option, to give the key a meaning, was not taken: the default response already holds the whole chunk, so a "full" mode has nothing to add.

## Fix provenance

- **SHA:** `6ddae3902` (`experiments`)
- **patch-id:** `622febee4510`

The commit was first made as `f80a8c9f4` on `fix/detail-level-refuse` and rebased onto `experiments` before the fast-forward. The patch-id is the same before and after the rebase.

## Tests added

`src/tools/semantic/detail_level.rs`: 4 unit tests (absent and `null` accepted; a string value refused and echoed; an empty string refused; a non-string value refused and echoed as JSON).

`src/tools/semantic/tests/detail_level.rs`: 4 tests. The schema does not declare `detail_level`. `SemanticSearch::call` refuses `"full"`, `"exploring"` and `""` by name, with a recoverable error, before any search. An explicit `null` is not refused. Every property in `input_schema` is named again in the code that serves `semantic_search` (`semantic_search.rs` before its test modules, `limit.rs` and `offset.rs`).

RED observed first: the schema test, the refusal test and the scan failed on the unfixed code. The scan named `detail_level` as the only property declared and never mentioned again, so the other properties of the tool pass it.

What the scan does not prove: that `call` reads each property correctly. It proves only that the name appears outside the schema. A read that ignores the value would pass it. The old test `semantic_search_schema_has_detail_level` asserted the schema declares `detail_level` and `offset`, so it was removed; `offset` stays covered by `offset_wiring.rs` and by the scan.

## Workarounds

None needed after the fix. Before it: drop `detail_level` from `semantic_search` calls; the response is always the full chunk.

## Resume

Done for `semantic_search`. Verified live on a server built from `6ddae3902` (2026-11-18): `semantic_search(query="refuse zero bound limit", limit=1, detail_level="full")` is refused with "'detail_level' is not a parameter of semantic_search — 'full' was not applied" and "Nothing was searched." The same call without `detail_level` returns the same result as before (`src/tools/tree.rs:1098-1114`), with its `score_note`.

The `unverified` note of the first version said no client-side layer (a hook or the companion plugin) was read. The live call reached the server and was refused there, so nothing between the client and the server hid the key from it.

Checked by reading, not by a live call: `symbols`, `references` and `tree` carry the same schema text, and each one does read it. `symbols` (`symbols.rs`) and `tree` (`tree.rs`) branch on `guard.mode` from `OutputGuard::from_input`; `references` (`references.rs`) takes `guard.max_results` from the same guard. They are not members of this bug. Not checked: whether `call_graph`, which reads `detail_level` by hand, honours every value its schema lists.

Not done: a test over all tools that every `input_schema` property is read by `call`. The scan added here covers `semantic_search` only. A text scan over `src/tools` would need a per-tool map from schema to the code that serves it.

## References

- Sibling bug about `offset`: `docs/issues/archive/2026-11-18-semantic-search-declares-offset-in-its-schema-and-never-reads-it.md`.
- Class: `docs/trackers/issue-clusters/IC-15-accepted-parameter-silently-dropped.md`.
