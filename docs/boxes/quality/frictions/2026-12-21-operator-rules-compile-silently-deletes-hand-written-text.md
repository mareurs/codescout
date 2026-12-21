---
kind: entry
status: inbox
title: operator-rules compile silently deletes hand-written text that sits between the BEGIN and END markers
created: 2026-12-21
entry_kind: friction
friction_kind: other
log:
- '2026-12-21 inbox created codescout:cde960ca-bd8c-487f-abf5-09e1a4cfa8c4'
session: cde960ca-bd8c-487f-abf5-09e1a4cfa8c4
severity: low
status_since: 2026-12-21
tool: operator-rules
---

2026-12-21: `codescout operator-rules compile` replaced everything between the BEGIN and END operator-rules markers in the four profile CLAUDE.md files. A hand-written "Decision Conflicts" section sat inside that block (no ledger row), so compile deleted it with no warning. `check` before the run reported only "missing OP-6", never the foreign text. Recovered from a copy taken before the run and re-inserted above the BEGIN marker; `check` is green.

Fix candidates: `check` reports text inside the markers that no ledger rule generates; or `compile` refuses, or keeps a `.bak`, when it would drop such text.
