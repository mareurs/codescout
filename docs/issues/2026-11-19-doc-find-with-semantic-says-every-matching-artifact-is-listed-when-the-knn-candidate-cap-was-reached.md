---
id: '9415e841d5db6401'
kind: bug
status: open
title: '`doc(find)` with `semantic` tells the caller that a short page is "every matching artifact that exists" when the KNN candidate cap was reached'
owners:
- marius
tags:
- cluster/capped-result-presented-as-complete
opened: 2026-11-19
severity: medium
unverified: 'Not established: the behaviour on the Qdrant backend (cap 8000; only the sqlite-vec backend was run); whether a real catalog reaches the cap in practice (the probe used 4100 chunk vectors of one axis; how many artifacts the live catalog holds was not counted); the `box_query` consequence (`has_more` false on a capped short page) is read from the code and was not run; that no test references the capped state in `find.rs` (the greps covered `src/librarian` and `docs/issues`). No fix exists, so there is no regression test.'
---

# BUG: `doc(find)` with `semantic` tells the caller that a short page is "every matching artifact that exists" when the KNN candidate cap was reached

## Summary

When `semantic_find` reaches its candidate cap before the page fills, it returns `exhausted: true` and, separately, `candidates_capped: true`. `doc(find)` (`src/librarian/tools/find.rs`) reads only `exhausted` and then states "this is every matching ARTIFACT that exists, not a truncated page". It never reads `candidates_capped`. A selective filter over a large corpus therefore gets a short or empty page presented as complete.

## Class fit

A result limited by a budget, the KNN candidate cap, comes back without the marker the caller can see: the marker, `candidates_capped`, is computed correctly in `semantic_find` and is then lost at the boundary to `doc(find)`, and the hint that is shown asserts the opposite. That is the trait of this class: a capped result presented as complete. It differs from the class's other members in that the shown hint is not silent: it affirmatively says the list is complete.

## Symptom (Effect)

Measured 2026-11-19 (probe below), with the sqlite-vec backend (candidate cap 4096): 4100 artifacts of kind `note` that are the nearest to the query, and 2 artifacts of kind `tracker` that are far from it. `doc(find, semantic="auth login flow", kind="tracker", limit=2, scope="all")` answers

```
count = 0
hints = {"semantic_starved":5,
         "semantic_starved_hint":"the filter excluded the nearest matches, so the KNN was widened 5x to fill this page -- these are the best REMAINING rows, not necessarily close ones. Compare `distance` across items, and re-run without the filter before concluding the corpus does not cover the query.",
         "semantic_exhausted":true,
         "semantic_exhausted_hint":"the KNN cap was reached before the page filled -- this is every matching ARTIFACT that exists, not a truncated page."}
```

and the same filter without `semantic` (`kind="tracker"`, `limit=5`) returns `count = 2`. The two trackers exist; the semantic answer says there are none and that the list is complete. The hint's first half ("the KNN cap was reached") is true and its second half is false.

## Reproduction

Measured 2026-11-19 on the branch `feat/memory-intent-core-20261119` at `502a45131`, with a scratch test appended to the `tests` module of `src/librarian/tools/find.rs` (not committed; removed after the run, `git status` clean afterwards). It copied `a_filter_that_excludes_the_nearest_matches_reports_starvation` with 4100 notes (more than the 4096 cap) and 2 trackers, built the context with `mk_ctx_with_embedder`, and printed `count` and `hints`:

```
TMPDIR=/var/tmp/sdd-bugs scripts/with-slot.sh cargo nextest run --workspace --no-default-features --no-capture -E 'test(scratch_probe_item7)'
```

The run took 7.8 s.

## Environment

Linux, Rust workspace, lean build, the in-memory catalog and the sqlite-vec artifact store (`SqliteVecArtifactStore`, `max_knn_k` 4096 at `src/librarian/artifact_store.rs:673-675`) with the test `MockEmbedder`. The Qdrant backend has `max_knn_k` unbounded by default (`:262-264`), so its cap is `K_CAP` 8000; not run.

## Root cause

Re-read by the filer on 2026-11-19:

- `semantic_find` (`src/librarian/catalog/find.rs`) takes `k_cap = K_CAP.min(store.max_knn_k())` (`:356-357`, `K_CAP` is 8000), widens `k` until the page fills, and at the cap returns `exhausted: !enough` and `candidates_capped: !enough && capped && !store_exhausted` (`:476-477`). `SemanticPage.candidates_capped` (`:293`) is documented as "Candidate discovery reached its K budget with a short artifact page; farther candidates may still exist".
- `find.rs` in the tools (`src/librarian/tools/find.rs:1008`) builds `starvation = (page.widenings, page.exhausted)` and nothing else from the page; `candidates_capped` is not read anywhere in that file (a grep of `src/librarian` on 2026-11-19 finds `candidates_capped` only in `catalog/find.rs`, `tools/context.rs` and a test in `adapter.rs`).
- When `exhausted` is true the hint is inserted unconditionally (`:1237-1245`): "this is every matching ARTIFACT that exists, not a truncated page".
- `box_query` (`src/memory/intent/boxes.rs:286-288`) derives `has_more` from `items.len() >= room`, so it inherits a short page as "no more entries".

Only three archived issues mention `K_CAP` or `candidates_capped` (a grep of `docs/issues` on 2026-11-19 for `K_CAP|candidates_capped`: `archive/2026-07-10-silent-cap-missing-overflow-signals-audit.md`, `archive/2026-08-27-semantic-find-fills-the-page-past-relevance-with-no-score.md`, `archive/2026-10-16-sqlite-artifact-knn-rejects-topic-context-widening.md`). The last fixed the same marker for `context` (`tools/context.rs:713` forwards it) and not for `find`.

## Evidence

The measurement above; the code lines above. The grep over `docs/issues` covered that directory and its `archive/` only, not the trackers or the memories.

## Hypotheses tried

None beyond the measurement. Source: whole-branch review of `feat/memory-intent-core-20261119`, `.superpowers/sdd/2026-11-19-memory-intent-core-step-1/progress.md` (git-ignored). Pre-existing in the librarian; the branch's `box_query` inherits it.

## Fix

Not started. Read `candidates_capped` in `find.rs` and, when it is true, replace `semantic_exhausted_hint` with a hint that the KNN cap was reached and the list may be incomplete (name the recovery: a narrower filter on the semantic query, or the non-semantic `find` with the same filter). Add a field `semantic_candidates_capped` beside `semantic_exhausted`. `box_query` should treat the capped case as `has_more`.

## Tests added

None. The bug is open.

## Workarounds

When a semantic `find` with a selective filter returns fewer rows than expected and `semantic_exhausted` is set, repeat the call without `semantic` (the filter alone), or without the filter.

## Resume

Turn the scratch test into a permanent one beside `a_filter_that_excludes_the_nearest_matches_reports_starvation` in `src/librarian/tools/find.rs` (4100 notes and 2 trackers; it asserts that the capped state is reported and the "every matching ARTIFACT" sentence is absent), then read `candidates_capped` at `:1008`. Check `docs/issues/2026-11-19-doc-find-returns-a-page-shorter-than-its-limit-after-dropping-rows-and-the-box-listing-reads-a-short-page-as-the-last.md` first: it concerns the same page.

## References

- `src/librarian/catalog/find.rs`, `src/librarian/tools/find.rs`, `src/librarian/tools/context.rs`, `src/librarian/artifact_store.rs`, `src/memory/intent/boxes.rs`
- `docs/trackers/issue-clusters/IC-13-capped-result-presented-as-complete.md`
- `docs/issues/archive/2026-10-16-sqlite-artifact-knn-rejects-topic-context-widening.md`
- `docs/issues/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/adrs/2026-08-27-negative-results-name-their-scope.md`
