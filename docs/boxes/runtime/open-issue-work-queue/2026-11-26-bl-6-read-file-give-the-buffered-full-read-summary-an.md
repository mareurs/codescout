---
kind: entry
status: done
title: 'BL-6: read_file: give the buffered full-read summary an incompleteness signal'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-6
**Task:** read_file: give the buffered full-read summary an incompleteness signal
**Status:** done
**Phase:** 1
**Bug:** [[2026-08-15-read-file-buffered-summary-has-no-incompleteness-signal]]
**Next:** DONE 2026-08-16 in 16a6b561. Two halves, not one: populate (complete:false + OverflowInfo with shown:0 literal and a hint naming the buffer handle) AND place (the renderer already rendered `hint`, but tail-appended it with the `Buffer:` line after an unbounded outline, so both were cut on exactly the files that needed them). Sequenced behind [[2026-11-26-bl-8-truncate-compact-cuts-from-the-tail-destroying-the:BL-8]] as the bug's own fix note required; uses its helpers.

### BL-6 — read_file: give the buffered full-read summary an incompleteness signal
**done**
