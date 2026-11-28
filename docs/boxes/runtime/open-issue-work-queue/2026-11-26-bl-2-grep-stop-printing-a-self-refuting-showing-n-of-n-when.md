---
kind: entry
status: done-archived
title: 'BL-2: grep: stop printing a self-refuting "Showing N of N" when collection hit the cap'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-2
**Task:** grep: stop printing a self-refuting "Showing N of N" when collection hit the cap
**Status:** done-archived
**Phase:** 1
**Bug:** [[2026-08-15-grep-showing-n-of-n-when-collection-hit-cap]]
**Next:** Archived 2026-08-16. Fixed in 4b77dff5, verified live. Root cause was sharper than filed: the display-capped branch is unreachable, so "N of N" was unconditional. Spun off [[2026-11-26-bl-31-grep-cap-grouped-s-file-diversity-round-robin-is:BL-31]].

### BL-2 — grep: stop printing a self-refuting "Showing N of N" when collection hit the cap
**done**
