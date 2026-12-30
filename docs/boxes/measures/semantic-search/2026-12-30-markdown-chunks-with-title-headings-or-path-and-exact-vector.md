---
kind: entry
status: live
title: 'Markdown chunks with title, headings or path, and exact vector search: no variant puts more documents in the top 5, nothing changed'
created: 2026-12-30
entry_kind: measurement
log:
- '2026-12-30 live created codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
status_since: 2026-12-30
---

**Question:** do more document questions get their document in the first 5 when a Markdown chunk carries its context, when a `# comment` in a code fence no longer starts a chunk, or when Qdrant searches exactly?

**Set:** 65 real agent queries with an answer in a document, from 7 projects (not in this repository, the queries are private), split before any score into 33 to choose and 32 to check. Rule written before the scores: choose by documents in the first 5, adopt at +2 or more on the check half.

**Build and index:** base `346dfff1e` plus the attached patch, `--features server-stack`; variants in an env switch. Dense only (`CODESCOUT_DISABLE_SPARSE=1`), CodeRankEmbed Q4_K_M, a Qdrant collection per variant, about 100,000 Markdown chunks each. 2026-12-30.

| Variant | Choose half, HNSW | Choose half, exact | Check half, HNSW | Check half, exact |
|---|---|---|---|---|
| base | 18 of 33 | 19 | 15 of 32 | 15 |
| headings in fences ignored | 20 | 20 | 17 | 15 |
| the same, with `title > parent headings` | 17 | 18 | not read | not read |
| the same, with `path :: title > parent headings` | 17 | 17 | not read | not read |

**Result:** none is adopted. The gain of the fence repair on the check half came from the approximate graph, not from the repair: with exact search it is 0. The order of the readings: HNSW first, then exact, after one row showed a base that missed a chunk with a high score which its own index held.

**HNSW recall, live index (392,000 points, 131 queries, limit 36, default `hnsw_ef`):**

| Group | recall@10 against exact | Queries that miss one of the 10 | Queries that miss the first hit | ms p50 | exact, ms p50 |
|---|---|---|---|---|---|
| documents | 0.939 | 36 | 4 | 9.0 | 69.4 |
| code | 0.965 | 28 | 5 | 8.4 | 70.2 |

`hnsw_ef` 512 gives 0.969 and 0.995 at about 20 ms.

**Does that loss cost answers?** Not on this set: an expected file is in the first 5 for 79 of 131 queries both ways, and in the first 10 for 95 both ways. The whole call takes 129 ms p50 against 63.

**For the next measure:** two indexes are two graphs. Compare chunking variants with `exact: true`, or a difference of 1 or 2 rows can be the graph. A repeated run does not show it, because one graph gives the same answer each time.

**Not measured:** hybrid search with the sparse leg.
