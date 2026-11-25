---
kind: entry
status: fixed
title: 'WIN-9: five real Windows lib failures, two of them product bugs'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-9
**Area:** test-portability
**Since:** 2026-06-09
**Ref:** 1d8cde48 (experiments)
**Old status:** fixed
**Summary:** Windows lib suite green: fixed 5 in-repo failures (detect_project_root marker-shadowing + is_denied \\?\ verbatim deny-bypass = 2 real bugs; plus open-file-handle, /tmp seed, canonical-root test fixes)

`test-portability` · **fixed** · 2026-06-09 · `1d8cde48` (experiments)
`detect_project_root` marker-shadowing and an `is_denied` verbatim deny-bypass were genuine defects; the other three were test fixes (open file handle, `/tmp` seed, canonical root).
