---
kind: entry
status: fixed-verified
title: search_by_description returns tied results in a different order on identical calls
closed: 2026-12-29
created: 2026-12-28
entry_kind: friction
friction_kind: other
log:
- '2026-12-28 inbox created codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
- '2026-12-29 inbox -> fixed-verified codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
session: 9d32b747-bd08-499d-bcae-e26b0c74690c
severity: low
status_since: 2026-12-29
tool: search_by_description
---

Measured 2026-12-29, build 6bff2da3e, Qdrant hybrid stack. The same query on the same index moves results between places from call to call, enough to move a file across rank 5 (gold set v1 gives 11 or 12 of 18).

Cause, checked with the same query sent straight to Qdrant: the dense list and the sparse list are each stable, but three fused points hold the same RRF score (0.5) and Qdrant returns them in a varying order. `hybrid_query` (src/retrieval/qdrant.rs) keeps the order it receives and sorts by no second key.

Fix idea: after the query, sort by score, then by a stable key (file_path, start_line). A tie at the cut of `limit` would still vary, because Qdrant cuts first; the default overfetch of 2x covers most of it.

**Fix merged (not yet installed):** `9bf39e550` + `f06138791` (Opus r2 APPROVE, merged into `experiments`). Added deterministic `(score desc, file_path, start_line, end_line, chunk_id)` tie-breaking across Qdrant (`hybrid_query` raises outer fusion limit to `dense_limit + sparse_limit` before sorting and truncating in Rust), sqlite-vec (all 3 strategies including `knn_query` tie-boundary expansion), `InMemoryCodeStore`, `merge_hits`, and `order_reranked_hits` (preserving retrieval `Hit::score` on rerank ties). Ready to verify live and close `fixed-verified` once installed.

## Closed

Verified live 2026-12-29 on the installed build 50950c93e (Qdrant hybrid stack): 18 questions of gold set v1, 5 identical calls each with documents on, limit 5: the order was the same in 18 of 18.
