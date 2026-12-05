---
kind: entry
status: superseded
title: The sqlite-vec artifact vector table stays one shared table per catalog, with an opt-in rebuild
anchors:
- src/librarian/indexer.rs#rebuild_artifact_vec_v2_at_dim sha256:d55a9e607a13f0da32406f236eccd84bc4434c44ea567e51a42de5f40fd617af
- src/librarian/indexer.rs#ensure_artifact_vec_v2_dim sha256:2f5d99c5cbe5c5ce43b5aa311904701a773a1ea23eea324a1c7de58e436a70bc
- src/librarian/derived_vectors.rs#ArtifactBackend sha256:2c45f579070b6071532829e438cc9a532c2164a970b64cef75f21eca35ba036c
closed: 2026-12-05
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-23 accepted confirmed codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-30 accepted confirmed codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-05 accepted -> superseded codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
source: migrated from docs/adrs/2026-07-20-artifact-vec-shared-catalog-boundary.md on 2026-11-23
status_since: 2026-12-05
---

**Decision:** The sqlite-vec table of artifact vectors stays one fixed-width table per user catalog, not namespaced per project or per embedding model; a dimension mismatch is a loud refusal, and the only way through it is the opt-in `LIBRARIAN_ARTIFACT_VEC_MIGRATE=1`, which backs up `catalog.db` and rebuilds the table at the new dimension.

**Scope:** The sqlite-vec artifact backend only (`ArtifactBackend::SqliteVec`, the table `artifact_vec_v2`): the daemon-free escape hatch, and the default on a lean build without `server-stack`. Not covered: the Qdrant backend, the default on the server build, which keeps one collection per project and so has no shared-table blast radius; the code-chunk and memory stores.

**Context:** Decided 2026-07-20. `catalog.db` is one file per user machine (`LIBRARIAN_DB`, else `catalog.db` in the data directory), shared by every project of the user's workspace. A `vec0` virtual table fixes the width of its embedding column at `CREATE VIRTUAL TABLE` time; it has no per-row dimension, and its rows are keyed only by id, with no project or model namespace. Before the change, a dimension mismatch always failed with `bail!`, and the only way past it was a hand-written `DROP TABLE`. One trigger of a mismatch was on record: one project's embedder changed after the catalog was indexed. No second project had needed another dimension in the same catalog at the same time. sqlite-vec is not legacy awaiting removal: it was kept on purpose as the escape hatch when the artifact index moved to Qdrant (for a machine with no Qdrant at all), so this migration path is permanent.

**Alternatives considered:**
- One table per model (`artifact_vec_<model_hash>`), so two projects could run two embedders at once. Lost: a sample of one; the project's rule of three forbids freezing an interface on it.
- Migrate silently on a mismatch. Lost: a destructive operation across projects must never be silent.
- Keep the hard `bail!` with no way through. Lost: every legitimate model change then needed undocumented manual SQL.

**Consequences:** Now easier: changing the embedding model of an indexed sqlite-vec catalog has one documented, backed-up recovery. Now harder: one user who sets the variable to fix their own mismatch drops the vectors of every project in that catalog, and the warning says "every project sharing this catalog" without naming them. That open follow-up is a real gap: `artifact.abs_path` holds every indexed project's root, so a `SELECT DISTINCT` of root prefixes before the drop would let the warning name them. It is not built as of 2026-11-23; the bug [[2026-11-23-the-artifact-vec-v2-dimension-rebuild-warns-about-every]] tracks it.

**Change scenarios absorbed:** A change of embedding model or backend on an existing sqlite-vec catalog. Not absorbed: two projects that need two different models permanently, at the same time.

**Revisit-when:** A second concrete project needs a different embedding model to coexist permanently in the same catalog; then the per-model table earns its cost.

**Evidence:** As of 2026-11-23:
- `src/librarian/indexer.rs:2070`: `ARTIFACT_VEC_MIGRATE_ENV = "LIBRARIAN_ARTIFACT_VEC_MIGRATE"`.
- `src/librarian/indexer.rs:1478-1519` (`ensure_artifact_vec_v2_dim`, the guard, called by `write_embeddings_v2_with` at `:1454` and by the backfill at `:1827`): the dimension is read from a row, or from the declared width of an empty table (`vec0_table_dim`, `:1525`); without the opt-in the mismatch is a `bail!` (`:1496-1507`) that names the variable and the shared table; with it, the generic warning at `:1509-1513`, then the rebuild.
- `src/librarian/indexer.rs:2102-2130` (`rebuild_artifact_vec_v2_at_dim`): a snapshot to `catalog.db.pre-vec-v2-dim-bak.<unix_ts>` for a file catalog, `DROP` and `CREATE VIRTUAL TABLE artifact_vec_v2 USING vec0(... FLOAT[<dim>])`, and the embed markers of `artifact_chunk` cleared.
- `src/librarian/indexer.rs:1813-1827`: a backfill scoped to one root refuses a dimension change; it requires `backfill-chunks --all` with the opt-in.
- `src/librarian/artifact_store.rs:22-32,42-43,81-84`: `ArtifactBackend { Qdrant, SqliteVec }`; Qdrant by default on the server build, one collection per project; sqlite-vec by default without `server-stack`.
- `src/librarian/catalog/mod.rs:424,496-497`: schema v11 creates `artifact_vec_v2`; v13 drops the v1 `artifact_vec` and its trigger.

## Amendments

**2026-09-15: the decision moves to `artifact_vec_v2`.** Chunk-grain retrieval (schema v11) added `artifact_vec_v2`, keyed by chunk id, and moved every writer and the KNN query onto it. The opt-in still rebuilt the v1 `artifact_vec`, which nothing queried, so after a model change it wrote a backup, rebuilt a table nothing read, and left semantic search failing against `artifact_vec_v2`, which had no migration. The decision is unchanged and now applies to `artifact_vec_v2`: the same variable runs `rebuild_artifact_vec_v2_at_dim`, the guard also reads the declared width of an empty table, and `artifact_chunk` rows survive the rebuild (`backfill-chunks` or a re-embedding reindex regenerates their vectors). Schema v13 drops `artifact_vec` and its cascade trigger once per catalog, gated on the version stamp, because an older binary sharing the catalog re-creates an empty v1 table on its next open. The open follow-up carries over unchanged.

## Closed

**Superseded by:** [[2026-12-05-the-sqlite-vec-artifact-vectors-live-in-a-per-checkout]]
