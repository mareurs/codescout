---
kind: entry
status: done
title: 'e8-5: schema.sql alone is not the old catalog''s shape'
closed: 2026-12-24
created: 2026-12-04
entry_kind: friction
log:
- '2026-12-04 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The E8-5 plan (Ruling C, Task 2 Step 2) says the frozen old schema is a copy of `src/librarian/catalog/schema.sql` minus the audit triggers and any sqlite-vec table. schema.sql holds neither: it has no audit triggers (removed in E8-1), and it lacks every table and column the migrations add (`catalog/mod.rs::apply_migrations_in_txn`): `entry_cite`, `ux_artifact_slug`, `entry_reservation`, `artifact_chunk` (+ v12/v14 columns), and the v4-v8 `artifact_augmentation` columns (`params_schema`, `append_mode`, `history_cap`, `entry_collection`, ...). A copy of schema.sql would fail `OldCatalog::from_connection` (no `entry_cite`, no `artifact_chunk`) and `AUGMENTATION_COLUMNS`.

**What I did:** Dumped `sqlite_master` of a real `Catalog::open_in_memory()` (schema + all migrations) with a throwaway test, and froze that shape, dropping `artifact_vec_v2` (vec0), its shadow tables and the `artifact_vec_v2_cascade_delete` trigger.

**Worth keeping:** a "fresh-DB schema file" in a migrating store is not the store's shape; freeze the post-migration `sqlite_master`, not the script.

## Closed

The work it describes has ended. Frozen old schema is no longer in the tree. (src/librarian/catalog/ no longer exists (e6b8d3df1); tests/fixtures/old-catalog-schema.sql also gone)
