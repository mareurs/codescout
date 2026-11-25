---
kind: entry
status: fixed
title: 'WIN-11: tool-count tests hardcoded the Unix count'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-11
**Area:** test-portability
**Since:** 2026-06-09
**Ref:** 5881ed09
**Old status:** fixed
**Summary:** server tool-count tests hardcoded Unix count of 22 (incl. peer); made cfg(unix)-aware (21 on Windows)

`test-portability` · **fixed** · 2026-06-09 · `5881ed09`
22 including `peer`; now `cfg(unix)`-aware, 21 on Windows.
