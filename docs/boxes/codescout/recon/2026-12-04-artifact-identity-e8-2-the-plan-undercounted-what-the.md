---
kind: entry
status: done
title: 'artifact-identity E8-2: the plan undercounted what the catalog reader removal touched'
closed: 2026-12-24
created: 2026-12-04
entry_kind: friction
log:
- '2026-12-04 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The E8-2 plan named the wrong `artifact.rs` path, missed that `RecoverableError` needed a `kind` field for the typed hex refusal to survive the bridge, and did not count about 230 hex-dependent tests, about 150 doctor direct-scan tests that seed the in-memory catalog, or the `audit` catalog lock in `doctor` (the plan Goal kept it for E8-3, the brief dropped that).

**What I did:** Scoped each as a ruling in the SDD ledger and fixed it inside the task; the doctor test seeding goes to E8-5 and the audit block to E8-3.

**Worth keeping:** Before planning a reader-removal slice, count the tests that seed the store being removed, not only the production readers; and copy the plan Goal's exemptions into every task brief.

## Closed

Learned: the rule or the fact is written where the evidence points. Skill: search the tree for the removed name and state what happens to each reader.

Evidence: ~/work/claude/claude-plugins/codescout-companion/skills/reconnaissance/references/seam-classes.md:17
