---
kind: entry
status: inbox
title: codescout box root view omits parent box prefix on single-collection ledgers, misleading agents into calling box <collection>
created: 2026-12-21
entry_kind: friction
friction_kind: other
log:
- '2026-12-21 inbox created codescout:anonymous'
severity: low
status_since: 2026-12-21
tool: box
---

When a box holds a single ledger collection (e.g. docs/boxes/team/bugs/readme.md), the root view `codescout box` prints `bugs (ledger)` instead of `team/bugs (ledger)`. Agents then invoke `codescout box bugs ...` or pick an ambiguous short name, triggering `no collection _ has a readme` refusals. Printing the full `<box>/<collection>` address (or showing the parent box key) would prevent the refusal on first call.
