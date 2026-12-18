---
kind: entry
status: inbox
title: box edit refuses an entry by its exact key when an older entry has the same title (layout record files such duplicates)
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

No detail given.

## Now

Fixed in 34ba61ebf (bug [[2026-12-18-two-live-entries-with-one-title-cannot-be-told-apart-edit]]): a write by exact key now reaches an entry whose title another entry has. Checked with the released binary in a scratch repo on 2026-12-18. fixed-verified waits on a scripts/friction-probe.py re-measurement.
