---
kind: entry
status: fixed-verified
title: box edit refuses an entry by its exact key when an older entry has the same title (layout record files such duplicates)
closed: 2026-12-20
created: 2026-12-17
entry_kind: friction
friction_kind: other
log:
- '2026-12-17 inbox created codescout:ea917d3d-8f7c-4625-b8b4-cc837616ca48'
- '2026-12-20 inbox -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: ea917d3d-8f7c-4625-b8b4-cc837616ca48
severity: low
status_since: 2026-12-20
tool: box
---

No detail given.

## Now

Fixed in 34ba61ebf (bug [[2026-12-18-two-live-entries-with-one-title-cannot-be-told-apart-edit]]): a write by exact key now reaches an entry whose title another entry has. Checked with the released binary in a scratch repo on 2026-12-18. fixed-verified waits on a scripts/friction-probe.py re-measurement.

## Closed

Verified fixed at HEAD c1592d562, 2026-12-20, by a re-read of the code. find_entry takes an exact key first and the title second (src/memory/intent/boxes.rs:1995-2008) and rewrite passes the entry key to the box functions (34ba61ebf); test a_write_by_key_reaches_each_of_two_live_entries_of_one_title (src/cli/boxes/write/rewrite.rs) covers now and close, and edit uses the same path. Residual: when the collection cannot be read leniently rewrite falls back to the title; the field re-measure with friction-probe.py is still pending.
