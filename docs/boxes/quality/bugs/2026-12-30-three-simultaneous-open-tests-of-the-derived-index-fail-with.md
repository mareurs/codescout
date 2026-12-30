---
kind: entry
status: open
title: Three simultaneous-open tests of the derived index fail with database is locked in a full gate on a loaded machine
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:a5df1763-2b2a-4ecd-a477-eb4ca3bf4205'
severity: med
status_since: 2026-12-30
---

**Seen:** the full gate of 1471c15ad, 2026-12-30, load average 31 to 40 on this machine. Three of 15959 tests failed:

- `librarian::derived::vectors::tests::simultaneous_opens_of_a_fresh_vectors_sidecar_all_succeed`: 7 of 480 opens, "database is locked"
- `librarian::derived::schema::tests::simultaneous_opens_of_a_fresh_derived_index_all_succeed`: 7 of 480 opens, "database is locked"
- `librarian::derived::reader::tests::concurrent_cold_opens_build_the_index_once`: "derived.db cannot be opened: DatabaseBusy"

**Not a plain regression:** all three passed in the full gate of c6260b230 an hour before, and nothing under `src/librarian/derived/` but `fanout.rs` changed between the two. They passed 5 of 5 times when run alone on 1f70e6424 a few minutes later.

**Why it may be real:** the tests stand for two processes that start together (`2026-11-23-two-codescout-cli-processes-that-start-together-can-fail`). On a loaded machine some statement of the open still answers busy, either past the deadline of `src/sqlite_wal.rs` or outside it. Which one is not known.

**Next:** run the three beside a load of about twice the number of cores, and print which statement returned busy and after how long.
