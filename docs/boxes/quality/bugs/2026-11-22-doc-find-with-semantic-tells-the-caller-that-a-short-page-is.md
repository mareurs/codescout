---
kind: entry
status: fixed
title: '`doc(find)` with `semantic` tells the caller that a short page is "every matching artifact that exists" when the KNN candidate cap was reached'
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: medium
status_since: 2026-11-22
unverified: 'RESOLVED: the cause is the dropped candidates_capped, read in the code and reproduced by the probe as a test on the sqlite-vec backend. Not run: the Qdrant backend, and a real catalog that reaches the cap.'
---

## Summary

When `semantic_find` reaches its candidate cap before the page fills, it returns `exhausted: true` and, separately, `candidates_capped: true`. `doc(find)` (`src/librarian/tools/find.rs`) reads only `exhausted` and then states "this is every matching ARTIFACT that exists, not a truncated page". It never reads `candidates_capped`. A selective filter over a large corpus therefore gets a short or empty page presented as complete.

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

`call` in `src/librarian/tools/find.rs` built `starvation = (page.widenings, page.exhausted)` and read nothing else from the page, so `candidates_capped` never reached the hints. When `exhausted` was true the hint always said the page was every matching artifact. Measured by the probe of 2026-11-19, now a test: 4100 notes and 2 trackers gave a short page with `semantic_candidates_capped` absent.

## Evidence

The measurement above; the code lines above. The grep over `docs/issues` covered that directory and its `archive/` only, not the trackers or the memories.

## Hypotheses tried

None beyond the measurement. Source: whole-branch review of `feat/memory-intent-core-20261119`, `.superpowers/sdd/2026-11-19-memory-intent-core-step-1/progress.md` (git-ignored). Pre-existing in the librarian; the branch's `box_query` inherits it.

## Fix

The tuple has a third field, `candidates_capped`. `exhausted_hint(capped)` words the hint: for a capped search it says farther matches may exist and names the recovery (a narrower query, or the same filter without `semantic`); for a corpus that ran out it keeps the sentence that the page is every matching artifact, without the false half that the cap was reached. A capped page adds `semantic_candidates_capped: true` beside `semantic_exhausted`. Not changed: `box_query` still derives `has_more` from the item count (`src/memory/intent/boxes.rs`); that is the entry `doc-find-returns-a-page-shorter-than-its-limit-after`, which concerns the same page. The Qdrant backend (cap 8000) was not run.

## Tests added

`a_page_short_because_the_candidate_cap_was_reached_does_not_claim_to_be_complete` in `src/librarian/tools/find.rs` (the probe, 7.8 s: 4100 notes, 2 trackers) and `the_exhausted_hint_claims_completeness_only_when_the_corpus_ran_out` (pure). A mutation that passes `false` for the capped state at the call fails the first. The suite `librarian::` has 4283 green tests.

## Workarounds

When a semantic `find` with a selective filter returns fewer rows than expected and `semantic_exhausted` is set, repeat the call without `semantic` (the filter alone), or without the filter.

## Resume

none for the hint. `box_query` has_more on a capped page is the open entry named above.

## References

- `src/librarian/catalog/find.rs`, `src/librarian/tools/find.rs`, `src/librarian/tools/context.rs`, `src/librarian/artifact_store.rs`, `src/memory/intent/boxes.rs`
- `docs/trackers/issue-clusters/IC-13-capped-result-presented-as-complete.md`
- `docs/issues/archive/2026-10-16-sqlite-artifact-knn-rejects-topic-context-widening.md`
- `docs/issues/archive/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`

## Fix provenance

- **SHA:** `5230da41e` (`experiments`)
- **patch-id:** `e5461fc59d9febca4b53e82d1508072ea9135bdd`
