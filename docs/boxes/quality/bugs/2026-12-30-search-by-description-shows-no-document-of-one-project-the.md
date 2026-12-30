---
kind: entry
status: fixed
title: 'search_by_description shows no document of one project: the approximate Qdrant search with the document filter returns 0 of 961 chunks'
closed: 2026-12-30
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
- '2026-12-30 open -> fixed codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
severity: high
status_since: 2026-12-30
---

**Symptom (2026-12-30, Qdrant 1.17.0, dense only, collection of 391,634 points, 11 projects):** in one project (4,315 chunks, 961 of them Markdown) a search never shows a document, and nothing says so: the page is filled with code.

**Verified:** the dense query of the document group returns 0 hits of 36 for 40 of 40 queries, also with `hnsw_ef` 512 and with the filter written as `must`. With `exact: true` the same query returns 36. The code group of that project and both groups of the other 10 projects return 36 of 36. A copy of the collection, made from a snapshot, shows the same.

**The milder form of the same defect:** in the other projects the approximate search misses some of the true first 10: recall 0.939 for documents and 0.963 for code over 131 real queries (36 and 30 queries miss at least one).

**Cause:** the approximate search walks a graph and does not reach the chunks that pass the filter. Why this one project is cut off completely is not verified.

**Tried on the copy: a payload index on `language`.** It does not bring the 0 back to 36. But it makes the exact search cheap, because the payload is on disk and the filter no longer reads it for each point. 131 queries, 3 rounds, interleaved, p50 / p95 in ms:

| Largest project (152,914 chunks) | Now | With an index on `language` |
|---|---|---|
| documents, approximate | 13.6 / 28.8 | 5.0 / 40.3 |
| documents, exact | 80.5 / 125.4 | 9.4 / 57.1 |
| code, approximate | 8.4 / 29.4 | 4.9 / 69.4 |
| code, exact | 81.7 / 104.3 | 9.7 / 43.1 |

The exact answers are the same on both in 393 of 393 comparisons. The index took 2.6 s to build.

**Fix shape (not decided):** add `language` to `CODE_PAYLOAD_INDEXES` (`src/retrieval/qdrant.rs`) and send `exact: true` on the dense leg, so no result is missed at about the cost of now.

**Not measured:** the hybrid stack, a loaded machine, and collections much larger than this one.

## Relations

**Relates to:** [[2026-12-30-markdown-chunks-with-title-headings-or-path-and-exact-vector]]

## Closed

Fixed in 4f0e06f5d on `experiments`, installed on the laptop as 0258a2f00 (2026-12-30). The dense leg is exact, and `language` is in `CODE_PAYLOAD_INDEXES`. One `codescout index` added the index to the live collection: 391,854 of 391,854 points.

Checked with the installed build on the live collection: 3 of 3 questions of the affected project now show 5 documents on the page, against 0 before.

Compared on a copy with the index, the build before the fix against the fix, 155 real questions: 40 pages changed. An expected file is seen in 104 of 131 rows (102 before) and in 13 of 24 rows of a second set (14 before): 3 rows won, 2 lost, both from places 12 and 14. Time of a whole call, p50: 76 ms against 69 in the largest project, 51 against 50 in the others. Before the index exists the largest project takes 167 ms against 70.

Not measured: the hybrid stack.
