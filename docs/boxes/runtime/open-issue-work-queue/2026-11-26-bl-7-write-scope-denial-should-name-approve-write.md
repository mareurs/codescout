---
kind: entry
status: done
title: 'BL-7: Write-scope denial should name approve_write'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-7
**Task:** Write-scope denial should name `approve_write`
**Status:** done
**Phase:** 1
**Bug:** [[2026-08-15-write-scope-denial-does-not-name-approve-write]]
**Next:** DONE 2026-08-16 in fe7732e2. The bug's title was wrong: the message DID name approve_write, as approve_write('<dir>') — a literal placeholder, in a positional form the tool does not accept (it takes a named `path`). So the 26% repeat was not a missing remedy but an unrunnable one. OutsideRoot already carried the directory; the bail arm matched { .. } and discarded it. The two hard denials now also say approve_write cannot grant them, and why.

### BL-7 — Write-scope denial should name approve_write
**done**
