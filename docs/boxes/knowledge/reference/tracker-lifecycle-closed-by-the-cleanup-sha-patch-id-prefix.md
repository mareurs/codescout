---
kind: entry
status: in-force
title: 'Tracker lifecycle: Closed by the cleanup (SHA / patch-id prefix)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- Duplicate readme: 1f6c2876d / 10fda70e26dc.
- `TreeProblem::Schema` is `{ rel_path, errors }`, no `collection`: ded35ad3f / ac222daa5c80.
- `CheckPolicy` rustdoc points at W-3; the ledger-scope check is an exhaustive `match` on `Lifecycle`: 7f79b8b7c / 61fc37e235d9.
- `scan.rs` tests run git with `LC_ALL=C`; one test asks for German to pin it: 943afee9e / 2123926a66d8.
- `checks.rs` tests moved to `checks/tests.rs`: a30b674b6 / 31001c8e9b53.
- Wording fixes from the reviews: 4d9a90d04 / 5c62af639a2e and 9939b4829 / 325603fba89d.

**Part of:** [[tracker-lifecycle-what-is-built-and-what-is-parked-updated]]
