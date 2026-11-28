---
kind: entry
status: done-archived
title: 'BL-23: a moved artifact''s frontmatter still asserts its pre-move id'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-23
**Task:** a moved artifact's frontmatter still asserts its pre-move id — drift that reads as authoritative
**Status:** done-archived
**Phase:** 3
**Bug:** [[2026-08-16-a-moved-artifacts-frontmatter-asserts-its-pre-move-id]]
**Next:** Archived 2026-08-16. Mechanism ec9e63d0 (move rewrites the id it mints, only when one is already present so prose trackers do not gain one); doctor check + sweep 05cf7ed5; sweep scoped to one root before writing 3db48ebf; the 91-file repair itself 79c6beb8. Live: 91 repaired, 0 failed, second dry-run 0 (idempotent). `move` was NOT the main cause — 5 of the 91 are active trackers never moved; migrate_v6's hash-form change re-keyed rows in place and its own module doc had already named stale external citations as the accepted cost. Residual, deliberately not done: the same drift exists in other repos on this machine (a pre-scope dry-run counted 207 across five), one `root=<repo>` call each.

### BL-23 — a moved artifact's frontmatter still asserts its pre-move id
**done**
