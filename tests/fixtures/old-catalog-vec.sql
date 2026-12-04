-- The old catalog's sqlite-vec table and its trigger, FROZEN with `old-catalog-schema.sql` (see
-- its header). Every old catalog that `Catalog::open` created or migrated holds them (the v11
-- migration in `src/librarian/catalog/mod.rs`). Kept apart because `vec0` exists only where
-- `codescout::sqlite_vec_ext::register()` has run: `tests/cli_cutover.rs` registers it and
-- applies this file after the schema, so the `codescout` binary, which never registers `vec0` on
-- the read path, reads a file shaped like an operator's. The in-crate `OldFixture` does not apply
-- it. It dies with `src/librarian/cutover/` in E8-6.

CREATE VIRTUAL TABLE artifact_vec_v2 USING vec0(
  id        TEXT PRIMARY KEY,
  embedding FLOAT[768]
);

CREATE TRIGGER artifact_vec_v2_cascade_delete
  AFTER DELETE ON artifact_chunk
BEGIN
  DELETE FROM artifact_vec_v2 WHERE id = OLD.chunk_id;
END;
