---
id: ddce387784532aa8
kind: bug
status: open
title: 'BUG: semantic_search accepts limit=1000 with no clamp, answers limit=0 with an opaque stack error, and returns no score'
owners:
- marius
tags:
- cluster/unclassified
- albert-feedback
- semantic_search
opened: 2026-11-17
severity: medium
---

# BUG: semantic_search accepts limit=1000 with no clamp, answers limit=0 with an opaque stack error, and returns no score

## Summary

On the current server build, `semantic_search` returns 1000 results for `limit=1000` (a 784 KB buffer), fails with `stack search failed: hybrid_query` for `limit=0`, and returns no relevance score in any result, so an unrelated query gives filler hits that look like answers. Reported by Albert (finding A-014, batch `albert-feedback-2026-11-part2`), who saw a different backend error for the first two cases.

## Class fit

No reserved class fits: an out-of-range bound reaches the retrieval backend unchecked, and the result shape carries no signal of relevance. `cluster/unclassified` keeps that uncertainty. The nearest class, `accepted-parameter-silently-dropped`, does not fit: the parameter is not dropped, it is passed on without a range check.

## Symptom (Effect)

Build `325a43f86`, 2026-11-17 (backend: the Qdrant stack):

```
semantic_search(query="outside root write approval", limit=1000) -> 1000 results, buffered 784267 bytes, no clamp notice
semantic_search(query="outside root write approval", limit=0)    -> {"ok": false, "error": "stack search failed: hybrid_query",
                                                                     "hint": "Stack reachable but query failed. Check `./scripts/retrieval-stack.sh ps` and qdrant logs …"}
semantic_search(query="chocolate cake recipe with strawberries", limit=3) -> 3 results (a test file, two `#[test]` slivers), no score field, "truncated": true
```

Albert, build `afac1bb72` (SQLite backend): `limit=1000` failed with `k value in knn query too large, provided 8000 and the limit is 4096`; `limit=0` returned an empty list with `truncated: true`; the unrelated query returned three results with no score.

## Reproduction

3/3 on `325a43f86` (the symptoms differ from Albert's for cases 1 and 2 because the backend changed). The missing score reproduces on both builds.

## Environment

Linux, Claude Code, server build `325a43f86` (8 commits behind HEAD `331d23d45`), index 1 commit behind, embedder `CodeRankEmbed` over a remote HTTP stack.

## Root cause

Not investigated.

## Evidence

- The three calls above, 2026-11-17.
- Related, other tools or backends: `docs/issues/archive/2026-10-16-sqlite-artifact-knn-rejects-topic-context-widening.md`, `docs/issues/archive/2026-08-27-semantic-find-fills-the-page-past-relevance-with-no-score.md` (same symptom for `doc find`), `docs/trackers/frictions/semantic-search-is-almost-unused.md`.

## Hypotheses tried

None.

## Workarounds

Keep `limit` between 1 and about 50. Judge a hit by reading it.

## Resume

Clamp `limit` to a stated maximum and say so. Reject `limit=0`. Return the similarity score per result and an optional floor. Name the cause in the stack error.

## References

- Ledger entry `2026-11-17-semantic-search-limit-1000-leaks-a-knn-error-limit-0-returns` in `docs/trackers/ledgers/albert-feedback/`.
