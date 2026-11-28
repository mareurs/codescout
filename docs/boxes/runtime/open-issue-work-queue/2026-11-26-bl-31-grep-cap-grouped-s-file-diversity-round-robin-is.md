---
kind: entry
status: done-archived
title: 'BL-31: grep: cap_grouped''s file-diversity round-robin is unreachable'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-31
**Task:** grep: cap_grouped's file-diversity round-robin is unreachable, so overflow hints name walk-order files not hot ones
**Status:** done-archived
**Phase:** 2
**Bug:** [[2026-08-16-grep-file-diversity-round-robin-never-runs]]
**Next:** Done, archived. Fix (1): COLLECTION_OVERSAMPLE=4 — collection walks to limit*4 candidates and cap_grouped trims to limit, so budget<total becomes normal and the round-robin finally runs. Simple mode only (context mode returns blocks flat). MAX_TOTAL_MATCH_BYTES untouched and still authoritative — the 4.4M-token incident was a BYTE bound, so oversampling the COUNT does not reopen it. Answered the Resume's sibling question first and it moved the boundary: references.rs is clean (LSP locations unbounded), display.rs no longer calls cap_grouped at all, but grep has TWO call sites — Grep::call AND grep_in_buffer — and the filing named one. [[2026-11-26-bl-2-grep-stop-printing-a-self-refuting-showing-n-of-n-when:BL-2]]'s dead 'Showing N of M' branch is now reachable and honest; its test fixture widened 3x3 -> 8x3 so it still genuinely caps, with every original assertion intact.

### BL-31 — grep: cap_grouped's file-diversity round-robin is unreachable
**done** — overflow hints named walk-order files rather than hot ones.
