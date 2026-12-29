---
kind: entry
status: live
title: 'Two groups against one list: code in the top 5 for 12 of 18 questions against 5 to 6, documents in the top 10 for 15 of 18 with both'
created: 2026-12-29
entry_kind: measurement
log:
- '2026-12-29 live created codescout:94e6d114-8ee7-4af0-a967-dea0f4bd389e'
status_since: 2026-12-29
topics:
- semantic-search
---

**Probe:** [[2026-12-28-does-search-by-description-find-a-document-as-well-as-a-code]], 18 code questions (gold set v1) and 18 document questions, 3 runs per build, 2026-12-29.

**Builds:** old `6bff2da3e` (the installed binary; `src/retrieval` and `src/tools/semantic` are the same as in the branch base `720207701`). New `62066cdf2`, branch `search-two-groups`, clean tree. Both with `--features server-stack`, Qdrant hybrid, no reranker. Each binary printed its `git_sha`.

**Indexes:** codescout `81226c2ec`, eduplanner-ui `d983d4890`, eduplanner-mobile `96c3ef5e4`. Load average 14 to 22 during the runs.

| Setting | Build | recall@5 per run, of 18 | recall@10 per run, of 18 | Same order in 3 runs | ms p50 / max | Bytes sent p50 | Full answer p50 |
|---|---|---|---|---|---|---|---|
| Code set, documents on, limit 10 | old | 5, 6, 5 | 8, 8, 8 | 2 of 18 | 186 / 289 | 8931 | 9366 |
| | new | 12, 12, 12 | 12, 12, 12 | 18 of 18 | 203 / 530 | 7986 | 9880 |
| Code set, documents off, limit 10 | old | 12, 12, 11 | 14, 14, 14 | 5 of 18 | 192 / 342 | 4622 | 10370 |
| | new | 12, 12, 12 | 14, 14, 14 | 18 of 18 | 198 / 2962 | 4620 | 10446 |
| Document set, documents on, limit 10 | old | 15, 15, 15 | 15, 15, 15 | 4 of 18 | 210 / 360 | 7053 | 9328 |
| | new | 0, 0, 0 | 15, 15, 15 | 18 of 18 | 206 / 303 | 8574 | 9964 |
| Document set, documents on, limit 5 | old | 15, 15, 15 | | 8 of 18 | 180 / 232 | 4338 | 4338 |
| | new | 14, 14, 14 | | 18 of 18 | 203 / 341 | 5572 | 5572 |

**Read it so:**
- The 0 of 18 comes from the layout. At limit 10 the first five places are code, so no document can be in the top 5 of the flat list. Counted among the document files only (run 1), the expected file is in the first 5 for 15 of 18 with both builds, and in the first 2 for 12 (old) and 14 (new).
- A code-first order wins the code set almost by construction. The document set is the check on that, and it loses one question at limit 5 (the question about how many students fit).
- The 2962 ms is one call of 54. That setting makes one store query, as the old build does. I did not look for its cause.

**Alternative split, 2 code places to 1 document** (3 runs with equal counts, build `d4784b258` with the constant changed): code set recall@10 13 of 18, document set recall@10 14 of 18 and, at limit 5, 12 of 18. The 1 to 1 split keeps more documents.

**Misses of the new build at limit 10.** Code set, documents on: index no longer matches the files; which lessons are selected; backend reachable; stream the chat answer; who is signed in; notices received (all not in the page). With documents off, the lessons question has rank 7 and the notices question rank 9. Document set: git directory not empty because of a language server; long command result as a summary; automatic planner moves a class (all not in the page, and not with the old build either).

**Other live checks, 9 questions on codescout** (one script, not in the probe):

| Check | old | new |
|---|---|---|
| 4 pages of 5: hits repeated / hits of one page of 20 that no page shows, of 180 | 7 / 7 | 3 / 2 |
| `path=src`, ms p50 | 212 | 235 |
| `path=docs/conventions`, ms p50 | 199 | 224 |
| `archived` only and include, ms p50 | 119 | 161 |
| sqlite-vec store, documents on, ms p50 (two rounds) | 370, 356 | 658, 706 |
| sqlite-vec store, documents off, ms p50 (two rounds) | 394, 385 | 383, 393 |

The sqlite-vec store pays for the second query: about 300 ms more per default search in an index of this size.

**Not valid, and why it is named here:** the first run of 2026-12-29 used a binary without `server-stack`. It read the empty sqlite store and gave empty pages, which looked like a recall of 0 and a stable order. `compare.py` now stops on such an answer.

**Not measured:** a working reranker, a project with few documents on the sqlite store, a machine at rest.

## Relations

**Relates to:** [[2026-12-28-does-search-by-description-find-a-document-as-well-as-a-code]]
