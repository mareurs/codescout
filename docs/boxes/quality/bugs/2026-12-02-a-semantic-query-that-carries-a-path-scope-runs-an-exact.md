---
kind: entry
status: open
title: 'A semantic query that carries a path scope runs an exact scan with one vec0 lookup per row: 58.6 s over 215,618 chunks, warm'
created: 2026-12-02
entry_kind: bug
log:
- '2026-12-02 open created codescout:26bc9a6e-fbfd-4f34-ad97-824155fd9755'
status_since: 2026-12-02
anchors:
- src/retrieval/sqlite_code_store.rs#query_within_path sha256:731ac81cedf6fd77d09fac86456237a4e15aa485df2444d35d5352d0826e1c95
---

## Summary

On the sqlite-vec backend, a semantic search that carries a `path` scope takes about a minute on an index of 215,618 chunks. The same query without a `path` takes 0.65 s. Every path-scoped `search_by_description` (and any caller of `RetrievalClient::search_code` with `SearchOpts.path`) pays this cost, in proportion to the number of chunks under the prefix.

## Symptom

codescout's own perf log for one query, warm (the 996 MB database was in the OS page cache, 52 GB `buff/cache`):

`op="semantic_search" phases=[("embed", 85), ("vector_query", 58613)] total_ms=58699`

The same query without a path scope, after the caller stopped passing `path`: `embed 83 ms, vector_query 651 ms`. With a profile filter applied after the query: 2.05 s in total.

## Reproduction

Build an index of about 200,000 markdown chunks with the sqlite-vec backend (the transcripts project: `codescout transcripts sync` on all five Claude Code profiles gave 215,618 chunks, db 996 MB), then run a query whose `SearchOpts.path` is the top directory of the index, for example `claude-code`. Found at branch `transcript-search`, base `6c4584bfc` (experiments); the slow form is commit `37876649e`, the fast form `7879fd886` of that branch.

## Root cause

`src/retrieval/sqlite_code_store.rs`, `query_within_path`: the statement selects the scoped rows of `code_chunk` and `CROSS JOIN`s `code_vec v ON v.chunk_id = c.chunk_id`, then computes `vec_distance_L2(v.embedding, vec_f32(?1))` for every row. The join is one point lookup into the vec0 virtual table per scoped row. Measured cost: about 270 µs per row (58.6 s over 215,618 rows). Not a disk cost: the second run was as slow as the first. The doc comment of the function says why it exists: the ordinary vec0 KNN has a global `k` ceiling (`VEC0_K_MAX = 4096`) and can return zero for a small path even if the path holds matches. Read, not profiled below the SQL level: the per-row vec0 lookup is the suspected dominant term.

## Evidence

The perf line above (`codescout::perf`, run with the binary built from `37876649e`, `RUST_LOG=codescout=debug`). The unscoped KNN path in the same file (`query`, the `loop` that doubles `k` up to `VEC0_K_MAX`) returned in 651 ms on the same database.

## Fix

Not started. Options: scan `code_vec` sequentially (no per-row lookup) and join the payload only for the best rows; or store `file_path` as a vec0 metadata column so the scope becomes part of the KNN; or document the cost and cap the scope size. A caller can avoid the cost today by not passing `path` and filtering the nearest `k <= 4096` chunks itself (what `transcripts search` does).

## Tests added

None.

## Resume

Reproduce with a synthetic index of 200,000 rows under one prefix, then time `query_within_path` against `query`. Decide between the three options above.
