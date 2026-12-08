---
kind: entry
status: fixed
title: 'A semantic query that carries a path scope runs an exact scan with one vec0 lookup per row: 58.6 s over 215,618 chunks, warm'
anchors:
- src/retrieval/sqlite_code_store.rs#query_within_path sha256:731ac81cedf6fd77d09fac86456237a4e15aa485df2444d35d5352d0826e1c95
closed: 2026-12-08
created: 2026-12-02
entry_kind: bug
log:
- '2026-12-02 open created codescout:26bc9a6e-fbfd-4f34-ad97-824155fd9755'
- '2026-12-07 open -> done codescout:932ac8e9-8d09-4045-a04b-882f544e2e6a'
- '2026-12-08 done -> fixed codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
status_since: 2026-12-08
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

Done 2026-12-07 (no schema change / no reindex required). `query_within_path` now counts the scoped rows via `idx_code_chunk_path` first and chooses the fast exact strategy:
- 0 scoped rows: returns empty immediately without touching `code_vec`.
- Small scope (`<= SMALL_SCOPE_POINT_LOOKUP_MAX = 128` rows): keeps the per-row `code_vec` point lookups, which beat a full-table scan for tiny scopes.
- Large scope (`> 128` rows): shares `knn_query` with unscoped `query`, scaling `initial_k` by `ceil(total / scoped)` (with 4x headroom when filtered/selective) up to `VEC0_K_MAX = 4096` and post-filtering on `path_matches` + exclusions in Rust. Whenever `>= limit` scoped rows survive or `fetched < k`, the result is mathematically exact in ~1 C-level `vec0` KNN pass (same ~0.65 s cost as an unscoped query).
- If `VEC0_K_MAX` is exhausted with `< limit` hits on a large scope, falls back to `query_within_path_sequential_scan`: one sequential scan of `code_vec` (`SELECT chunk_id, embedding FROM code_vec`) checking a `HashSet` of eligible `chunk_id`s and computing Euclidean L2 in Rust, then hydrating only the winning `limit` rows from `code_chunk` (eliminating N per-row `vec0` point lookups even in the worst case).

## Tests added

- `large_scope_past_vec0_ceiling_falls_back_to_sequential_scan` (`src/retrieval/sqlite_code_store.rs`): forces a large scope (`> 128` rows) behind `VEC0_K_MAX + 1` closer chunks outside the scope and verifies exact ranking + path exclusion via the sequential scan fallback.
- `scoped_strategies_agree_on_ranking_and_scores` (`src/retrieval/sqlite_code_store.rs`): asserts identical `chunk_id` order and L2 scores (`< 1e-5`) across `query_within_path_point_lookup`, `knn_query`, and `query_within_path_sequential_scan`, plus sibling-prefix isolation (`src` vs `src-other`).

## Resume

Reproduce with a synthetic index of 200,000 rows under one prefix, then time `query_within_path` against `query`. Decide between the three options above.

## Closed

Verified 2026-12-08: the exactness tests scoped_strategies_agree_on_ranking_and_scores and large_scope_past_vec0_ceiling_falls_back_to_sequential_scan pass. The speed-up was NOT re-measured on a 200,000-chunk index; the 58.6 s figure is the old one.
