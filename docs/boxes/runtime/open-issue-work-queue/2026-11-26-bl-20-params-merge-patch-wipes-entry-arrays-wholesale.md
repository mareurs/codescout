---
kind: entry
status: done-archived
title: 'BL-20: params merge-patch wipes entry arrays wholesale'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-20
**Task:** params merge-patch wipes entry arrays wholesale — no guard, no report, no git backup; gave entries an update path (`update_entry`) + always-on counts
**Status:** done-archived
**Phase:** 1
**Bug:** [[2026-08-16-params-merge-patch-wipes-entry-arrays-with-no-guard]]
**Next:** Fixed in 02a87a83 (fixes 2/3/4; fix 1's shrink guard deliberately skipped — an update path means nobody takes the dangerous one). This very row was flipped with update_entry, entries_total 24

### BL-20 — params merge-patch wipes entry arrays wholesale
**done** — gave entries an update path (`update_entry`) plus always-on counts.
