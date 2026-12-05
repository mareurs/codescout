---
kind: entry
status: accepted
title: The sqlite-vec artifact vectors live in a per-checkout sidecar, and a new embedding dimension recreates its table
confidence: high
created: 2026-12-05
entry_kind: decision
log:
- '2026-12-05 accepted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-12-05
anchors:
- src/librarian/derived_vectors.rs#SqliteVecDerivedStore sha256:038f108f2db74e234197619a47dda08ee311120640b309bf7bd090c8ee73ae74
- src/librarian/derived/vectors.rs#open_in sha256:05ed134f52ccfc6a6cbf91d0a0df4b2b18a47365418431d8a5cb3bcd7cb69917
---

**Supersedes:** [[2026-11-23-the-sqlite-vec-artifact-vector-table-stays-one-shared-table]]

**Decision:** The sqlite-vec artifact vectors live in `chunk_vec`, a vec0 table in a vectors sidecar under `.codescout/` of each checkout, never in one table shared by every project. A vector of a new dimension drops and recreates `chunk_vec` in the same transaction that clears the store's markers. No environment variable and no backup file is involved.

**Scope:** The sqlite-vec backend of the derived vector store (`SqliteVecDerivedStore`) only. The Qdrant backend keeps one collection per project.

**Context:** The earlier decision kept one fixed-width `artifact_vec_v2` table in the machine-wide `catalog.db`, because a dimension change there dropped the vectors of every project, so it needed an opt-in (`LIBRARIAN_ARTIFACT_VEC_MIGRATE=1`) and a backup. E8 removed that catalog. The derived index is per checkout, and so is the vectors sidecar. A dimension change now reaches one checkout and loses only vectors that a re-embed rebuilds from the files.

**Alternatives considered:**
- Keep the shared table and the opt-in. Lost: the shared catalog no longer exists, so there is nothing to share and nothing to protect.
- Refuse a dimension change until the user deletes the sidecar. Lost: the sidecar is derived data, so a silent recreate costs one re-embed and the refusal costs a manual step.

**Consequences:** Now easier: changing the embedding model needs no flag and no backup. Now harder: a dimension change drops the whole table of that checkout at the next upsert, so the next search must wait for the re-embed.

**Change scenarios absorbed:** A change of embedding model or dimension on one checkout. Two checkouts with two models at once also work, because each has its own sidecar.

**Revisit-when:** A second store backend needs one table across checkouts.

**Evidence:** As of 2026-12-05: `SqliteVecDerivedStore::upsert` in `src/librarian/derived_vectors.rs` reads the table's dimension with `table_dim` and, on a mismatch, runs `DELETE FROM marker WHERE store_id = ?1` and `DROP TABLE chunk_vec` inside one immediate transaction. The test `a_new_dimension_recreates_the_table_and_forgets_the_markers` pins it. `derived::vectors::open_in` opens the sidecar of one checkout.
