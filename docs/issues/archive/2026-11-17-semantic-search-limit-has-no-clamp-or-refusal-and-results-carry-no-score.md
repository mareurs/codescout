---
id: 845143bbc2704041
kind: bug
status: fixed
title: 'BUG: semantic_search accepts limit=1000 with no clamp, answers limit=0 with an opaque stack error, and returns no score'
owners:
- marius
tags:
- cluster/unclassified
- albert-feedback
- semantic_search
closed: 2026-11-18
opened: 2026-11-17
severity: medium
unverified: 'STANDING — the cause chain in a failed stack query is covered by unit tests and a text scan of the five call sites in SemanticSearch::call. No real stack failure was provoked live: every invalid input tried (an unknown project_id, an empty query, limit=0) is refused or answered before it reaches the backend, and the stack is shared by other sessions.'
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

Three gaps, one per symptom.

1. `limit` reached the retrieval backend unchecked, so `limit=0` and `limit=1000` failed or succeeded differently on each backend. `resolve_limit` (`src/tools/semantic/limit.rs`) now refuses `limit=0`, runs a larger value at `MAX_LIMIT` (100) and says so in `limit_note`.
2. No score reached the caller. The score of a hit has three meanings: cross-encoder (`rerank_score`), similarity (dense-only stacks) and RRF rank fusion, which is `1 / (1 + rank)` whatever the index holds and so cannot tell a match from filler. `stamp_scores` (`src/tools/semantic/score.rs`) shows `score` only when it measures relevance, and says why in `score_note` when it does not. On the default stack (hybrid, reranker off) no result carries a score.
3. The tool printed a stack failure with `{e}`, which shows only the outer `anyhow` context (`hybrid_query`) and drops the cause. `stack_search_failed` (`src/tools/semantic/search_error.rs`) prints the chain with `{e:#}`.

A fourth gap, in the first fix: the compact text of a buffered result omitted `limit_note`, so a caller that read only the text never learned its limit was lowered. `format_semantic_search` now shows `limit_note`, `score_note` and the score of each row.

## Evidence

- The three calls above, 2026-11-17.
- Related, other tools or backends: `docs/issues/archive/2026-10-16-sqlite-artifact-knn-rejects-topic-context-widening.md`, `docs/issues/archive/2026-08-27-semantic-find-fills-the-page-past-relevance-with-no-score.md` (same symptom for `doc find`), `docs/trackers/frictions/semantic-search-is-almost-unused.md`.

## Hypotheses tried

None.

## Workarounds

Keep `limit` between 1 and about 50. Judge a hit by reading it.

## Resume

Done. Verified live on a server built from `b7f76f30b` (2026-11-18): `limit=0` is refused with "limit must be at least 1"; `limit=1000` returns 100 results, `$.limit_note` is set, and the compact text shows `limit_note` and `score_note`; the results carry no `score` on the default hybrid stack.

Not verified live: a result carrying `score` (this stack is hybrid, so only the unit tests of `stamp_scores` cover the dense-only and reranked branches, and no test reaches the `dense_only` value `SemanticSearch::call` passes), and the cause chain of a failed stack query (see `unverified`).

## Fix provenance

- **SHA:** `8e245c66e` (`experiments`)
- **patch-id:** `143aef685808`
- **SHA:** `8e4b0dac3` (`experiments`)
- **patch-id:** `4eea7367f278`
- **SHA:** `b7f76f30b` (`experiments`)
- **patch-id:** `635eda40ddc1`
- **SHA:** `b5fb604f2` (`experiments`)
- **patch-id:** `b5e2db0f867e`

The second commit classifies `DEFAULT_LIMIT` and `MAX_LIMIT` for the result-cap gate, which the first commit had left red.

## Tests added

- `src/tools/semantic/limit.rs`: 8 unit tests (absent, 25, exactly 100, 101, 1000, "1000" as a string, 0 refused, "many" falls back); `src/tools/semantic/tests/limit_wiring.rs`: `limit=0` refused through `SemanticSearch::call`.
- `src/tools/semantic/score.rs`: 8 unit tests for `stamp_scores`; `src/tools/semantic/tests/score_format.rs`: 3 tests for the compact text.
- `src/tools/semantic/search_error.rs`: 4 tests, one a text scan that fails if a call site formats the stack error with plain `{e}`.
- Gate green on `experiments` after each fix. Not covered by a test: the `limit_note` and `score` stamps inside `SemanticSearch::call`, which needs a populated retrieval stack (`cap_probe.rs` row `semantic_search.max_limit` records this).

## References

- Ledger entry `2026-11-17-semantic-search-limit-1000-leaks-a-knn-error-limit-0-returns` in `docs/trackers/ledgers/albert-feedback/`.
