---
kind: entry
status: fixed
title: Vectors with no marker are never removed from the derived store
closed: 2026-11-28
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** A derived vector that has no marker in the sidecar (`.codescout/derived.db.vectors`, table `marker`) is never removed from the checkout's derived store, because `reindex` builds the stale set from the markers alone. Such a vector counts as `unresolved` in every semantic `doc(find)` whose neighbourhood reaches it, forever, while the derived unresolved hint promises that a reindex removes it. Who is affected: any opted-in checkout (sqlite-vec or Qdrant) after a crash or a marker write failure in the derived embed phase.

**Symptom:** a semantic `doc(find)` keeps reporting `hints.unresolved: N` with `derived_unresolved_hint_text` ("... a reindex removes them"), and `librarian(action="reindex", scope="project")` reports `derived_embed.removed: 0` on every run while the count stays.

**Reproduction:** on branch `feat/e5a-derived-vectors-20261122` at `efe8ed61d4bd434f837d78df286fd2dab6aeb6d1`: (1) in an opted-in checkout, run the derived reindex so that a batch's `store.upsert` lands but `vectors::record` fails (kill the process between the two, or hold a write lock on the sidecar past its busy timeout); (2) delete the document that holds one of that batch's chunks and commit; (3) run `librarian(action="reindex", scope="project")` again: `removed` is 0; (4) run a semantic `doc(find)` whose query is near the deleted chunk: `unresolved` counts it, on every later run too.

**Root cause:** in `reindex_derived::run` (`src/librarian/tools/reindex_derived.rs:227`), the stale set is `marked_any_model` (`vectors::marked_ids`, `src/librarian/derived/vectors.rs:106`) minus the live chunk ids (`reindex_derived.rs` ~359-364). `flush_batch` (`reindex_derived.rs:158`) upserts first and records the markers after, and a failed `record` is only an error line, so the store can hold a vector the markers do not name. Measured by reading the code at that SHA. Found by the final whole-branch review of plan E5a (finding M-1), 2026-11-22.

**Evidence:** `let mut stale: Vec<String> = marked_any_model.into_iter().filter(|id| !live.contains(id.as_str())).collect();` (`reindex_derived.rs`, the stale block after the last `flush_batch`).

**Fix:** design from the review. Add a way to list the store's own ids to `DerivedVectorStore` (sqlite-vec: `SELECT chunk_id FROM chunk_vec`; Qdrant: a scroll over the collection's `chunk_id` payload), and build the stale set from the store's ids (union the markers) minus the live chunk ids, then remove those vectors and forget their markers as today.

**Tests added:** none yet. The fix needs: an `InMemoryDerivedStore` that holds a vector for a chunk with no marker and no live row, and an assertion that one reindex removes it (`removed: 1`) and a semantic find then reports no `unresolved`.

**Resume:** add the id listing to the trait and the three stores, then change the stale set in `reindex_derived::run`, test first.

## Closed

Fixed in 5550c885f (patch-id 3573e80799f3) on experiments, reviewed by an Opus reviewer and green in the gate: Fixed: reindex now removes derived vectors that have no marker. DerivedVectorStore gained `stored_ids()`, implemented for the sqlite-vec store (SELECT chunk_id FROM chunk_vec), Qdrant (paginated scroll of the chunk_id payload) and InMemory, and delegated or stubbed in the test doubles. `reindex_deri
