---
kind: entry
status: done
title: 'e8-5: row_from_sql and snapshot_catalog had no direct tests to move'
closed: 2026-12-24
created: 2026-12-04
entry_kind: friction
log:
- '2026-12-04 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The E8-5 plan (Task 1 Step 2, Ruling B) says the tests of `row_from_sql` and `snapshot_catalog` move with them. No test named or called either directly: `row_from_sql` was covered only through `catalog::augmentation::get` round-trips with the catalog writer (`catalog/augmentation.rs` tests), and `snapshot_catalog` only through `backup_db` in `catalog/migrate_v6.rs` (`the_v6_backup_contains_rows_still_in_the_wal`), both of which need `Catalog`.

**What I did:** Wrote new raw-connection tests next to the moved items: `cutover::old_rows::tests::an_augmentation_row_reads_each_column_into_its_field` and `an_augmentation_table_without_a_row_column_is_an_error`; `derived::old_catalog::tests::the_snapshot_holds_rows_still_in_the_wal` (with an `fs::copy` control). Commit c8e99efc5 on e8-5-catalog-deleted.

**Worth keeping:** A plan line "move the tests of X" needs a grep for X's direct test callers first; an item covered only through a deleted wrapper has none to move, and its claims have to be re-stated against the new home.

## Closed

The work it describes has ended. Tests were written; E8-5 landed. (commit c8e99efc5)
