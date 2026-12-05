---
kind: entry
status: wontfix
title: The artifact_vec_v2 dimension rebuild warns about every project sharing the catalog without naming them
closed: 2026-12-05
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-12-05 open -> wontfix codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
severity: low
status_since: 2026-12-05
---

**Summary:** With `LIBRARIAN_ARTIFACT_VEC_MIGRATE=1`, a dimension mismatch on the sqlite-vec artifact backend drops and recreates `artifact_vec_v2`, the one table every project of the user's `catalog.db` shares. The warning says the chunk vectors of "every project sharing this catalog" are deleted, but it does not name those projects. A user who sets the variable to fix their own project's mismatch cannot see which other projects lose their vectors. Affected: users of the sqlite-vec backend (the escape hatch, and the default on a build without `server-stack`) with more than one project in one catalog.

**Symptom:** The log line at `src/librarian/indexer.rs:1509-1513`, verbatim from the source: `"{ARTIFACT_VEC_MIGRATE_ENV}=1: rebuilding artifact_vec_v2 {existing_dim}->{dim} — this deletes chunk vectors for every project sharing this catalog; re-run backfill-chunks to regenerate them"`. The refusal without the variable (`:1496-1507`) has the same generic wording. No project root is named, and the tool's response does not name any.

**Reproduction:** Not run; read from the code at `e0d5e0d0432539d0080cd1462e449a092aa2623a`. With a sqlite-vec catalog indexed at one embedding dimension, change the embedder to a model with another dimension, set `LIBRARIAN_ARTIFACT_VEC_MIGRATE=1` and run `backfill-chunks --all`: `ensure_artifact_vec_v2_dim` logs the warning above, then `rebuild_artifact_vec_v2_at_dim` drops the table.

**Root cause:** `ensure_artifact_vec_v2_dim` (`src/librarian/indexer.rs:1478-1519`) builds the warning from the two dimensions only. The data to name the projects is in the same catalog: `artifact.abs_path` (`src/librarian/catalog/schema.sql:4`) holds the absolute path of every indexed artifact, so a `SELECT DISTINCT` of project-root prefixes before the drop would give the list. Recorded as an open follow-up of the decision `[[2026-11-23-the-sqlite-vec-artifact-vector-table-stays-one-shared-table]]` (and of its source ADR of 2026-07-20, with medium confidence that the query is cheap at that point). Measured by reading the code on 2026-11-23; no run.

**Evidence:** `src/librarian/indexer.rs:1509-1513` (the warning), `:1496-1507` (the refusal), `:2102-2130` (`rebuild_artifact_vec_v2_at_dim`: snapshot, `DROP TABLE IF EXISTS artifact_vec_v2`, `CREATE VIRTUAL TABLE`).

**Fix:** None yet. Before the rebuild, query the distinct project roots that have rows in `artifact_chunk` / `artifact_vec_v2`, name them in the warning, and, where the caller has a response, in the response.

**Tests added:** None.

**Resume:** Decide where a project root is derived from `artifact.abs_path` (the workspace registry may already map a path to its project), then add the list to the warning in `ensure_artifact_vec_v2_dim` with a test that indexes two roots into one in-memory catalog and asserts both are named.

## Closed

Moot. The shared `artifact_vec_v2` table and its opt-in rebuild are gone (see 2026-12-05-the-sqlite-vec-artifact-vectors-live-in-a-per-checkout). A dimension change now recreates the table of one checkout only, so no warning needs to name other projects.
