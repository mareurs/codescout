---
kind: entry
status: done
title: 'BL-14: read_file: force=true silently discarded on whole-file reads'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-14
**Task:** read_file: force=true silently discarded on whole-file reads
**Status:** done
**Phase:** 3
**Bug:** [[2026-08-15-read-file-force-ignored-on-full-reads]]
**Next:** Fixed and archived 2026-08-17 in 2703410e (experiments). Neither filed option: B was already true in the schema and Iron Law 1, and A would have let force defeat the output budget. The live defect was the silent discard, fixed at two surfaces — the overflow hint and the schema description.

### BL-14 — read_file: force=true silently discarded on whole-file reads
**done**
