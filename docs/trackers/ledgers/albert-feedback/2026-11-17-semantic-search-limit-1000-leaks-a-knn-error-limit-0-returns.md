---
kind: entry
status: known
title: 'semantic_search: limit=1000 leaks a knn error, limit=0 returns an empty truncated list, and results carry no score'
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: bug
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 open -> known codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: med
status_since: 2026-11-17
surface: semantic_search
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-014, reported 2026-11-17. Severity is med for the missing score and low for the two limit cases.

**Did:** Codescout repository. The index was 662 commits behind HEAD (known, left that way on purpose).

1. `semantic_search(query="outside root write approval", limit=1000)`
2. `semantic_search(query="outside root write approval", limit=0)`
3. `semantic_search(query="chocolate cake recipe with strawberries", limit=3)`

**Expected:** (1) a clamp or a refusal that names the maximum. (2) a refusal, or at least no `truncated: true` on an empty list. (3) either no results, or results with a score so the caller can see they are unrelated.

**Got:**

```
1: {"ok": false,
    "error": "stack search failed: k value in knn query too large, provided 8000 and the limit is 4096",
    "hint": "Query failed. The lite stack has no daemon or container to check: the error above names the cause. If it names the embedder, verify CODESCOUT_EMBEDDER_URL and EMBED_API_KEY."}
2: {"results": [], "total": 0, "truncated": true, "truncated_hint": "results capped at `limit`; raise `limit` for more …"}
3: three results from Python test files (tools/setup-ab-eval/test_tasks.py, tools/setup-ab-eval/tasks.py,
   tests/test_phase1b_step4.py) with file_path, line range, source and content, and no score field.
```

The error in 1 says 8000 although the request said 1000: the backend asks for more candidates than `limit`. The hint sends the caller to the embedder settings, which are fine.

**Repro:** 3/3. Case 3 does not depend on the stale index: the missing score is in the response shape.

**Re-check 2026-11-17 (server build `325a43f86`):** the missing score reproduces. The backend changed since Albert's build (SQLite to the Qdrant stack), so the other two cases differ: `limit=1000` returned 1000 results with no clamp notice (784 KB buffered), and `limit=0` failed with `stack search failed: hybrid_query`. Filed as `docs/issues/archive/2026-11-17-semantic-search-limit-has-no-clamp-or-refusal-and-results-carry-no-score.md`.

**Cost:** An agent cannot tell a good hit from filler. The first two cases cost a confusing detour into embedder configuration.

**Known?** Related, not the same tool: `docs/issues/archive/2026-10-16-sqlite-artifact-knn-rejects-topic-context-widening.md` (same backend limit, other trigger) and `docs/issues/archive/2026-08-27-semantic-find-fills-the-page-past-relevance-with-no-score.md` (same symptom for `doc find`). Albert compared those by title only. Related friction: `docs/trackers/frictions/semantic-search-is-almost-unused.md`.

**Idea:** Clamp `limit` to the backend maximum and say so. Reject `limit=0`. Return the similarity score per result and an optional floor.
