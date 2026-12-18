---
kind: entry
status: fixed-verified
title: box add ignores --revisit_by and edit refuses revisit_by on open and waiting entries, naming no status or field that takes the date
closed: 2026-12-18
created: 2026-12-17
entry_kind: friction
friction_kind: other
log:
- '2026-12-17 inbox created codescout:ea917d3d-8f7c-4625-b8b4-cc837616ca48'
- '2026-12-18 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: ea917d3d-8f7c-4625-b8b4-cc837616ca48
severity: low
status_since: 2026-12-18
tool: box
---

In consumer/residuals (statuses open, waiting, fixed, accepted, dropped, superseded): box add --revisit_by 2026-12-24 printed ignored --revisit_by; edit with JSON fields.revisit_by refused: status open takes no revisit_by date, remove revisit_by; the same for status waiting. The refusal does not say which status takes the field or how a collection declares one. Workaround: the date went into the body. Fixed in 11b07c27d: the refusal now names the statuses that take a revisit_by (or says that no status of the collection does), and add reads --revisit_by; the build 6eeffb52d contains it.

## Closed

Remeasured 2026-12-18 on usage.db: row 625275 (build 43db9a28c, holds 11b07c27d) is box add --revisit_by into a collection with no blocked or deferred status; it is read and refused with the fixed text ("status \"open\" takes no revisit_by date ..."); row 625266 (scratch add --revisit_by) succeeds. Evidence is the logged rows, not a scripts/friction-probe.py run.
