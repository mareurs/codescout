---
kind: entry
status: done
title: 'e8-5: the doctor submodule tests never held a Catalog; only doctor.rs mod tests did'
closed: 2026-12-24
created: 2026-12-04
entry_kind: friction
log:
- '2026-12-04 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The E8-5 Task 3 brief listed `doctor/derived_tests.rs`, `doctor/umbrella_tests.rs`, `doctor/scope.rs` tests and `link_scan` tests as `Catalog` users. A grep at `f6df1ff7e` found `Catalog`/`catalog::` in none of them; every site was in `src/librarian/tools/doctor.rs` `mod tests` (and `tools/testfixture.rs::old_catalog_seeded`). The 15 `cat.conn` uses were 10 `entry_indegree(.., &cat.conn)` args, 2 helper bodies (`test_docs`, `seed_artifact`, both `artifact` only) and 3 `old_catalog_seeded` closures that DROP/ALTER tables of the old file (export tests).

**What I did:** Scoped T3 to doctor.rs + testfixture.rs; the 3 closures moved to `OldFixture::conn`.

**Worth keeping:** A plan's file list built from a module tree is a guess; grep the type name per file before budgeting work per file.

## Closed

The work it describes has ended. File list of one E8-5 task. (src/librarian/catalog/ no longer exists (e6b8d3df1))
