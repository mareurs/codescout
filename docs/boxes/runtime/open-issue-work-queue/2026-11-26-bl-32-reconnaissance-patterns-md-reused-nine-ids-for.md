---
kind: entry
status: done
title: 'BL-32: reconnaissance-patterns.md reused nine ids for unrelated lessons'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-32
**Task:** reconnaissance-patterns.md reused nine ids for unrelated lessons — SPLIT by suffix in 52fca682; the underlying hand-allocation cause is still open ([[2026-11-26-bl-30-friction-adding-one-tracker-entry-costs-four:BL-30]])
**Status:** done
**Phase:** 3
**Bug:** [[2026-08-16-reconnaissance-ledger-reuses-ten-ids-for-different-lessons]]
**Next:** 2026-08-21: fixed properly. The suffix split from 52fca682 was itself still broken (suffixed ids like R-72b can never be defined or cited — digit→letter is not a word boundary), so renumbered the surviving 7 to fresh ids [[reconnaissance-patterns:R-109]]–[[reconnaissance-patterns:R-115]] instead, across the live file, the archive companion, and every real citation. [[2026-11-26-bl-30-friction-adding-one-tracker-entry-costs-four:BL-30]] (the underlying hand-allocation cause) is separately mitigated — find() now surfaces entry_collection so callers don't hand-resolve the workflow.

### BL-32 — reconnaissance-patterns.md reused nine ids for unrelated lessons
**open** — split by suffix already; the hand-allocation cause is [[2026-11-26-bl-30-friction-adding-one-tracker-entry-costs-four:BL-30]].
