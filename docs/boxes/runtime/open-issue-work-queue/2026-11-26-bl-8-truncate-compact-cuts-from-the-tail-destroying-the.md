---
kind: entry
status: done
title: 'BL-8: truncate_compact cuts from the tail, destroying the overflow signal'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-8
**Task:** `truncate_compact` cuts from the tail, destroying the overflow signal
**Status:** done
**Phase:** 2
**Bug:** [[2026-08-15-truncate-compact-tail-cut-destroys-overflow-signal]]
**Next:** DONE 2026-08-16 in bb2a9625. All nine sites moved producer-side; truncate_compact deliberately untouched (a tail cut is correct for prose). Two helpers in format.rs: overflow_head + insert_below_header. The second exists because placing the note FIRST broke 4b77dff5's grep test, which requires the header line to carry the `capped` marker — both hold with the note second. Three further tail-placed signals came along, unnamed in the bug: grep completeness_warning, tree depth_capped, symbols [lsp warming]. Verified live on a real 28KB symbols result.

### BL-8 — truncate_compact cuts from the tail, destroying the overflow signal
**done**
