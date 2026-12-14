---
kind: entry
status: dropped
title: 'Test-Design Discipline: (2 of 2) One test per branch; both sides of every condition'
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

Ask: **what in the environment, rather than in the code, decides whether this test can fail?**
A service that happens to be up, a file that happens to exist, a clock, a locale, a network
that resolves. Then pin that thing in the fixture — here, one line pinning
`CODESCOUT_QDRANT_URL` to an unreachable port, which is also what made the fix
mutation-verifiable. Pin toward the *failing* condition, not away from it: forcing
`CODESCOUT_ARTIFACT_BACKEND=sqlite-vec` would have made the tests equally hermetic and
permanently incapable of catching the bug.

2026-08-13 adds a blunter instance of the same family, worth knowing **before** touching
retrieval. `src/retrieval/qdrant.rs` marks **every** real-Qdrant test `#[ignore]`, so
CI never runs any of them; sqlite's `real_vec0_*` tests are neither ignored nor
feature-gated and do run, because sqlite-vec needs no daemon.

**Counted 2026-11-27:** `qdrant.rs` holds **8** ignored real-Qdrant tests, among them
`qdrant_creates_collection_with_dense_and_sparse`,
`qdrant_hybrid_query_excludes_paths`,
`qdrant_hybrid_rrf_query_excludes_paths_on_both_prefetch_legs` and
`qdrant_worktree_union_ranks_the_delta_by_relevance_not_by_rank_position`, plus **5**
non-ignored pure filter and schema unit tests (`build_query_filter_*` and similar). `src/retrieval/sqlite_code_store.rs` holds **5** `real_vec0_*` tests and **0**
ignored. So one backend has 8 tests none of which run, the other has 5 that all do. So the backend most
contributors actually run has no automatic coverage, and the one they mostly don't is
verified — an asymmetry that is easy to invert in your head and get backwards.

The consequence is a design constraint, not just a testing note: put every decision that
can be wrong in a **pure function** that compiles and runs everywhere, and leave each
backend holding only a mechanical, mirrored translation. `#[ignore]` is a third way a test
cannot fail where you are, beside `#[cfg]`-never-compiled and
environment-supplies-the-condition — and unlike those two it is invisible in a green
`cargo test` summary except as a number nobody reads.

### Corollary: a first measurement is a warm-up artifact until a second one agrees

Not a test-design rule strictly, but it fails the same way — a number that looks legitimate
because it has units and is internally consistent. Three instances on 2026-08-07 (W-14):
sparse embed read 146.8 ms cold and **16.8 ms** warm (8.7×, and it fed a shipping decision);
the `audit_doc_refs` tally migrated by up to 69 refs cold and was byte-identical warm; and
`resolve_file_symbol` returned `SymbolMissing` for symbols that exist when the server answered
before finishing indexing — the same trap promoted from a latency error into a false claim
about the code. In a benchmark, discard the first iteration and **say in the write-up that you
did**; a mean over a run that started cold folds a one-off into every per-item number.

**Part of:** [[test-design-discipline-review-lenses]]

### Closed

Archived 2026-12-14 at the operator's word; the sections EXECUTED is not TESTED and indeterminate are kept as their own entries. The examples of this section come from the old catalog (2026-07-17): dst_ref is no longer in src, resolve_cite_ref still is. The ideas are not written in docs/conventions or knowledge/laws under these terms (searched 2026-12-14); that docs/conventions/testing-discipline.md covers some of them in other words was estimated by term counts, not read line by line.
