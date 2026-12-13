---
kind: entry
status: in-force
title: 'Gate speed measurements (2026-11-01): Lean vs default lane overlap (nextest test lists)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

5475 of 5476 lean lib tests also run in the default lane (lean-only: retrieval::client::selection_tests::no_url_with_a_bare_model_name_selects_nothing_local_without_a_local_backend). Shared tests: 1389 s process time in lean (~55 s wall under nextest). Default-only: 2717 tests, 546 s process time. The overlap is not pure waste: the lean lane catches cfg-dependent runtime failures (gate-ordering.md, 2c6f2677 case).

**Part of:** [[gate-speed-measurements-2026-11-01]]
