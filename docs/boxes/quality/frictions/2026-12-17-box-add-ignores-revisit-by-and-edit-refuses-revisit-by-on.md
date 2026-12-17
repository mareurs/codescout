---
kind: entry
status: inbox
title: box add ignores --revisit_by and edit refuses revisit_by on open and waiting entries, naming no status or field that takes the date
created: 2026-12-17
entry_kind: friction
friction_kind: other
log:
- '2026-12-17 inbox created codescout:ea917d3d-8f7c-4625-b8b4-cc837616ca48'
session: ea917d3d-8f7c-4625-b8b4-cc837616ca48
severity: low
status_since: 2026-12-17
tool: box
---

In consumer/residuals (statuses open, waiting, fixed, accepted, dropped, superseded): box add --revisit_by 2026-12-24 printed ignored --revisit_by; edit with JSON fields.revisit_by refused: status open takes no revisit_by date, remove revisit_by; the same for status waiting. The refusal does not say which status takes the field or how a collection declares one. Workaround: the date went into the body.
