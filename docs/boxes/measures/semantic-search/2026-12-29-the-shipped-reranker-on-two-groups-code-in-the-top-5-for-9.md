---
kind: entry
status: live
title: 'The shipped reranker on two groups: code in the top 5 for 9 of 18 questions against 12 without it, and about 700 ms more per search'
created: 2026-12-29
entry_kind: measurement
log:
- '2026-12-29 live created codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
status_since: 2026-12-29
---

**Question:** does `CODESCOUT_RERANK=1` find the expected file more often, now that a page holds a code group and a document group?

**Setup, 2026-12-29:** installed build `a8b7bc07b`, Qdrant hybrid. Reranker `bge-reranker-v2-m3-Q4_K_M` on `llama-server`, image and flags of `reranker-amd` in `docker-compose.yml`, RX 7800 XT. Gold set v1 (18 code questions) and the document set (18), 3 runs, arms in turn in each run, questions of [[2026-12-28-does-search-by-description-find-a-document-as-well-as-a-code]]. The script reads `score_note` of each answer: the reranker ran in 216 of 216 calls of the arm "on", so no fallback counts as a rerank. Load average about 30.

| Setting | Reranker | recall@5 per run, of 18 | recall@10 per run, of 18 | ms p50 / p90 |
|---|---|---|---|---|
| Code set, documents on, limit 10 | off | 12, 12, 12 | 12, 12, 12 | 206 / 303 |
| | on | 9, 9, 9 | 9, 9, 9 | 916 / 1450 |
| Code set, documents off, limit 10 | off | 12, 12, 12 | 14, 14, 14 | 214 / 339 |
| | on | 9, 9, 8 | 13, 13, 13 | 886 / 1296 |
| Document set, documents on, limit 10 | off | 0 (layout) | 15, 15, 15 | 238 / 333 |
| | on | 0 (layout) | 15, 15, 14 | 902 / 1637 |
| Document set, documents on, limit 5 | off | 14, 14, 13 | | 213 / 318 |
| | on | 13, 13, 13 | | 528 / 886 |

**Rule, written before the run:** on by default for a rise of 3 or more of 18 in recall@5 on code, at most 1 lost document and at most 150 ms; optional for the same rise at a higher cost; else the advice leaves `score_note`. The result is a loss of 3 at 700 ms, so the advice is gone.

**It had room to help.** With documents off, 4 of the 6 misses are among the 20 candidates that the reranker gets (chunk places 7, 9, 12 and 19). It lifts two of them into the top 5 (the chat answer, the notices) and pushes five others out of it. The other two misses are at place 58 and beyond place 100: a reranker cannot reach them.

**The file path helps, but not enough.** The reranker gets the text of a chunk and not its path. The same 20 candidates, one pass, documents off, recall@5 / @10: plain order 12 / 14, text alone 9 / 13, path before the text 11 / 13.

**Same verdict as 2026-08-07** (23 of 75 points with it, 26 without it, about 570 ms), on other questions and an older search.

**Limits:** 18 questions; one model, quantized; a loaded machine, so read the times as a comparison and not as absolute. In run 3 one or two answers per setting changed order with the reranker off. 20 calls in a row give one order; one changed document had been indexed again between the runs. I did not look for the cause in the other project.

**Not measured:** another cross-encoder, the unquantized weights, TEI.

**Script:** `files/<this entry>/rerank_measure.py`; it needs a reranker on port 48083.
