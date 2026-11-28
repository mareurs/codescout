---
kind: entry
status: done-archived
title: 'BL-33: the librarian guard keys on YAML quoting, leaving trackers unprotected'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-33
**Task:** the librarian guard keys on YAML quoting, so 15 of 27 trackers (incl. this queue) are unprotected
**Status:** done-archived
**Phase:** 1
**Bug:** [[2026-08-16-librarian-guard-misses-quoted-frontmatter-ids]]
**Next:** Archived 2026-08-16. Fixed in 29f0c015, verified live on all four cases. Predicate is now (stamped id, quoting-insensitive) OR (augmented, via catalog oracle) — NOT catalog membership, which would have refused docs/RELEASE.md and all of docs/.

### BL-33 — the librarian guard keys on YAML quoting, leaving trackers unprotected
**done** — 15 of 27 trackers, this queue included.
