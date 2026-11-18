# A-014 — `semantic_search`: `limit=1000` leaks a backend error, `limit=0` returns an empty truncated list, and no result carries a score

- **Kind:** bug
- **Severity:** med (no score) / low (the two limit cases)
- **Surface:** `semantic_search`
- **Date:** 2026-11-17
- **Build:** afac1bb72

**Did:** codescout repository; the index is 662 commits behind HEAD (known, left that way on purpose).

1. `semantic_search(query="outside root write approval", limit=1000)`
2. `semantic_search(query="outside root write approval", limit=0)`
3. `semantic_search(query="chocolate cake recipe with strawberries", limit=3)`

**Expected:** (1) a clamp or a refusal naming the maximum; (2) a refusal, or at least no `truncated: true` on an empty list; (3) either no results, or results with a score so the caller can see they are unrelated.

**Got:**

```
1: {"ok": false,
    "error": "stack search failed: k value in knn query too large, provided 8000 and the limit is 4096",
    "hint": "Query failed. The lite stack has no daemon or container to check: the error above names the cause. If it names the embedder, verify CODESCOUT_EMBEDDER_URL and EMBED_API_KEY."}
2: {"results": [], "total": 0, "truncated": true, "truncated_hint": "results capped at `limit`; raise `limit` for more …"}
3: three results from Python test files (tools/setup-ab-eval/test_tasks.py, tools/setup-ab-eval/tasks.py,
   tests/test_phase1b_step4.py) with file_path, line range, source and content, and no score field.
```

The error in 1 mentions 8000 although the request said 1000 (the backend asks for more candidates than `limit`); the hint sends the caller to the embedder settings, which are fine.

**Repro:** 3/3, measured 2026-11-17. Case 3 is independent of the stale index: the missing score is in the response shape.

**Measured:** 2026-11-17: the three calls, output read.

**Root cause:** not investigated.

**Evidence:** quoted above.

**Cost:** an agent cannot tell a good hit from filler; the first two cost a confusing detour into embedder configuration.

**Known?** Related, not the same tool: archived `docs/issues/archive/2026-10-16-sqlite-artifact-knn-rejects-topic-context-widening.md` (same backend limit, other trigger) and `docs/issues/archive/2026-08-27-semantic-find-fills-the-page-past-relevance-with-no-score.md` (same symptom for `doc find`). Neither file is in the local catalog; compared by title only.

**Idea:** clamp `limit` to the backend maximum and say so; reject `limit=0`; return the similarity score per result and an optional floor.
