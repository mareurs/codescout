---
kind: entry
status: inbox
title: With CODESCOUT_RERANK=1 and no reranker running, score_note still advises to set CODESCOUT_RERANK=1
created: 2026-12-28
entry_kind: friction
friction_kind: other
log:
- '2026-12-28 inbox created codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
session: 9d32b747-bd08-499d-bcae-e26b0c74690c
severity: low
status_since: 2026-12-28
tool: search_by_description
---

Seen 2026-12-29, build 6bff2da3e. With the variable set and nothing on the reranker port, the search falls back to the fused order. The only sign is `reranker degraded: rerank send` in the log. The answer carries the normal `score_note` ("Set CODESCOUT_RERANK=1 to rank with a cross-encoder"), so the caller reads that the switch is off, and a measure of reranking silently measures the plain order.

Fix idea: when the reranker was asked for and failed, the note says so.
