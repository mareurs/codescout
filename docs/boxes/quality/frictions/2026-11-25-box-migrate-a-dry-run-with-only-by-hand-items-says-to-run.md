---
kind: entry
status: inbox
title: 'box migrate: a dry run with only by-hand items says to run --apply'
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-25
tool: codescout box migrate
---

When the plan holds only items that need a manual fix, the dry run still ends with the line to run --apply. Apply then has nothing to do, so the line sends the operator to a step that changes nothing.
