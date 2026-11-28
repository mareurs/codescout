---
kind: entry
status: fixed
title: Qdrant-backed derived store cannot recover from an embedding-dimension change
closed: 2026-11-23
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-23 open -> fixed codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-23
---

**Summary:** On a checkout whose derived vector store is Qdrant (the per-checkout collection `{cfg}derived_chunks_<basename>_<hash>`), an embedding model change that changes the vector dimension leaves the store unusable until someone deletes the collection by hand. Every derived upsert is refused, the markers of the old model stay, and every `reindex` embeds the whole derived corpus again. Who is affected: any opted-in checkout on the Qdrant backend that swaps to a model of another dimension. It is not a regression: the old Qdrant artifact store (`src/librarian/artifact_store.rs`, `QdrantArtifactStore::ensure`, ~399) has the same limit. It is loud: `doc(find, semantic)` returns a recoverable refusal that names the collection. The sqlite-vec backend recovers by itself (`SqliteVecDerivedStore::upsert` recreates the table and forgets the markers on a new dimension).

**Symptom:** after the model swap, `librarian(action="reindex", scope="project")` reports `derived_embed.errors` with one `<chunk_id>: upsert failed: ...` line per chunk (Qdrant refuses the vector size), `derived_embed.embedded` stays 0, and the next `reindex` embeds every chunk again. A semantic `doc(find)` returns the dimension refusal from `find_semantic_derived::dimension_refusal`, which names the collection.

**Reproduction:** on branch `feat/e5a-derived-vectors-20261122` at `efe8ed61d4bd434f837d78df286fd2dab6aeb6d1`: (1) an opted-in checkout (root `.gitignore` commits `/.codescout/derived.db*`) with `artifact_backend` Qdrant; (2) run `librarian(action="reindex", scope="project")` with a model of dimension N; (3) set an embedding model of dimension M != N and restart; (4) run the reindex again, twice, and read `derived_embed`; (5) run `doc(action="find", semantic="...")`.

**Root cause:** `QdrantDerivedStore::upsert` (`src/librarian/derived_vectors_qdrant.rs:81`, the `ensured` flag at :100-105) calls `QdrantWrap::ensure_artifacts_collection` (`src/retrieval/artifact.rs:49`), which returns `Ok` as soon as the collection exists and never compares its vector size with `dim`. So the collection keeps dimension N and Qdrant refuses each batch of dimension M. `reindex_derived::run` (`src/librarian/tools/reindex_derived.rs:227`) takes markers under the new model key only, so `todo` is the whole corpus on every run, and `flush_batch` records no marker for a refused batch. Measured by reading the code at that SHA; the cost of one full derived embed is 348 s cold at 48,925 chunks on this repository (the E5a measurement, commit `efe8ed61d`).

**Evidence:** `ensure_artifacts_collection`: `if self.collection_exists(name).await? { return Ok(()); }` (`src/retrieval/artifact.rs:50-52`). Found by the final whole-branch review of plan E5a (finding [[test-escape-hardening:I-1]]), 2026-11-22.

**Fix:** design from the review. Add `async fn dimension(&self) -> anyhow::Result<Option<usize>>` and `async fn recreate(&self, dim: usize) -> anyhow::Result<()>` to `DerivedVectorStore` (`src/librarian/derived_vectors.rs:28`). Qdrant reads the collection's `dense` vector size, deletes and recreates the collection, and resets its `ensured` state; sqlite-vec maps them onto `table_dim` and its existing recreate path. In `reindex_derived::run`, before embedding, compare `store.dimension()` with `svc.embedder.dimensions()`; on a mismatch call `vectors::forget_model(&mut sidecar, &store_id)` FIRST and then `store.recreate(dim)`, so a crash between the two leaves vectors without markers, which re-embed on the next run (the safe direction). Stop the embed loop after the first batch that fails with a dimension error, so a mismatch the probe missed costs one batch and not the corpus. Fix before E8, or before the derived store is the only store.

**Tests added:** none yet. The fix needs: a store double that reports dimension N, a service of dimension M, and an assertion that the reindex forgets the markers, recreates the store, and then lands every chunk; a mutation that recreates before forgetting must fail an ordering test; plus an ignored live-Qdrant test beside `derived_vectors_qdrant.rs`'s existing one.

**Resume:** implement the two trait methods and the pre-embed probe in `reindex_derived::run`, test first.

## Closed

Fixed by E5c Task 1 on integration/identity-e4-e8-20261117: 3dfbca5c3 (patch-id 0721fe1423d6) and 39837be24 (patch-id 7ba0f4530ccd), merged as fast-forward to 47cbdba84. reindex_derived::run probes the store dimension (embedding a probe string when the embedder has not learned its width), forgets the markers, then recreates the store; the loop stops after the first batch with a dimension error. Verified: unit tests with an in-memory store double and the real sqlite-vec store, full gate green on 47cbdba84, clippy with server-stack clean. NOT verified: the live-Qdrant test (ignored, no server on this machine), and the Qdrant error wording was read from the qdrant-client 1.17 source, not from a running server. Tracked in the local box identity-e5-e8 residuals.
