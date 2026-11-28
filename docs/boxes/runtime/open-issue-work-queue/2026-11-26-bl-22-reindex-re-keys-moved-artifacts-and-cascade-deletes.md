---
kind: entry
status: done-archived
title: 'BL-22: reindex re-keys moved artifacts and cascade-deletes their events'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-22
**Task:** reindex re-keys moved artifacts and cascade-deletes their events — `move` breaks the `id == hash(abs_path)` invariant, so the next reindex destroyed 11 events of history while reporting removed: 0
**Status:** done-archived
**Phase:** 1
**Bug:** [[2026-08-16-reindex-rekeys-moved-artifacts-and-cascades-away-their-events]]
**Next:** Fixed in 2d8c7f39, verified live by archiving its own bug file: move reported id_changed with 4 events grafted, and the following reindex reported added:0 with the catalog event count unchanged at 1843

### BL-22 — reindex re-keys moved artifacts and cascade-deletes their events
**done** — one reindex destroyed 11 events while reporting `removed: 0`.
