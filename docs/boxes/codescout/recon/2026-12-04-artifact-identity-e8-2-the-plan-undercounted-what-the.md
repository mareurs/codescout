---
kind: entry
status: open
title: 'artifact-identity E8-2: the plan undercounted what the catalog reader removal touched'
created: 2026-12-04
entry_kind: friction
log:
- '2026-12-04 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-12-04
---

**What happened:** The E8-2 plan named the wrong `artifact.rs` path, missed that `RecoverableError` needed a `kind` field for the typed hex refusal to survive the bridge, and did not count about 230 hex-dependent tests, about 150 doctor direct-scan tests that seed the in-memory catalog, or the `audit` catalog lock in `doctor` (the plan Goal kept it for E8-3, the brief dropped that).

**What I did:** Scoped each as a ruling in the SDD ledger and fixed it inside the task; the doctor test seeding goes to E8-5 and the audit block to E8-3.

**Worth keeping:** Before planning a reader-removal slice, count the tests that seed the store being removed, not only the production readers; and copy the plan Goal's exemptions into every task brief.
