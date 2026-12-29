---
kind: entry
status: fixed-verified
title: With CODESCOUT_RERANK=1 and no reranker running, score_note still advises to set CODESCOUT_RERANK=1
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

Seen 2026-12-29, build 6bff2da3e. With the variable set and nothing on the reranker port, the search falls back to the fused order. The only sign is `reranker degraded: rerank send` in the log. The answer carries the normal `score_note` ("Set CODESCOUT_RERANK=1 to rank with a cross-encoder"), so the caller reads that the switch is off, and a measure of reranking silently measures the plain order.

Fix idea: when the reranker was asked for and failed, the note says so.

**Fix merged (not yet installed):** `9bf39e550` + `f06138791` (Opus r2 APPROVE, merged into `experiments`). Added `RerankOutcome { Disabled, Applied, Failed(String) }` across `search.rs`, `reranker.rs` (rejecting incomplete/duplicate/out-of-range responses), `score.rs` (sanitized failure `score_note` never advising `Set CODESCOUT_RERANK=1`), and all search paths in `semantic_search.rs`. Ready to verify live and close `fixed-verified` once installed.

## Closed

Verified live 2026-12-29 on the installed build 50950c93e: with CODESCOUT_RERANK=1 and nothing on the reranker port, score_note says that the reranker failed, gives the cause (connection refused) and says that the results fell back to rank fusion. It no longer advises to set the variable.
