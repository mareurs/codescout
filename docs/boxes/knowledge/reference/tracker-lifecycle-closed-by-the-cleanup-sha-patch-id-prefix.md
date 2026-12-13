---
kind: entry
status: dropped
title: 'Tracker lifecycle: Closed by the cleanup (SHA / patch-id prefix)'
closed: 2026-12-13
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

- Duplicate readme: 1f6c2876d / 10fda70e26dc.
- `TreeProblem::Schema` is `{ rel_path, errors }`, no `collection`: ded35ad3f / ac222daa5c80.
- `CheckPolicy` rustdoc points at W-3; the ledger-scope check is an exhaustive `match` on `Lifecycle`: 7f79b8b7c / 61fc37e235d9.
- `scan.rs` tests run git with `LC_ALL=C`; one test asks for German to pin it: 943afee9e / 2123926a66d8.
- `checks.rs` tests moved to `checks/tests.rs`: a30b674b6 / 31001c8e9b53.
- Wording fixes from the reviews: 4d9a90d04 / 5c62af639a2e and 9939b4829 / 325603fba89d.

**Part of:** [[tracker-lifecycle-what-is-built-and-what-is-parked-updated]]

## Closed

Archived 2026-12-14 at the operator's word. A build log of the tracker lifecycle plans of 2026-11-11 to 2026-11-14; the code it describes is in src/librarian/lifecycle/ (checked: CHECK_NAMES and the write functions match). Its unfiled open defects and parked items are copied to runtime/residuals, entry 2026-12-13-lifecycle-code-open-defects-and-parked-items-copied-from-an.
