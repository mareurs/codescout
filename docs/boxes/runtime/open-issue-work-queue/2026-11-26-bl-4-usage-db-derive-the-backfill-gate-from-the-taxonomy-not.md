---
kind: entry
status: done-archived
title: 'BL-4: usage.db: derive the backfill gate from the taxonomy, not a hand-maintained integer'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-4
**Task:** usage.db: derive the backfill gate from the taxonomy instead of a hand-maintained integer
**Status:** done-archived
**Phase:** 1
**Bug:** [[2026-08-16-backfill-gate-not-derived-from-the-taxonomy]]
**Next:** Done, archived. const BACKFILL_VERSION deleted; PRAGMA user_version now stores an FNV-1a fingerprint over const ERR_FAMILIES (the 38 emittable families, enumerable for the first time). Gate compares for equality, so every DB on an old sequential marker re-classifies once and is stamped. The guard that deletes the human step reads the file's own source and pins ERR_FAMILIES to the classifier in BOTH directions — mutation-verified by adding an arm without listing it, which fails by name. Fingerprint pinned against a fixed vector (an independent python3 run settled it, not my hand arithmetic). Per-row err_family_version deliberately not built: an opened DB now converges, so NULL means 'no arm exists'. Gate: 3968 tests, clippy, fmt.

### BL-4 — usage.db: derive the backfill gate from the taxonomy, not a hand-maintained integer
**done**
