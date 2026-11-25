---
kind: entry
status: fixed
title: 'WIN-6: peer module does not compile on Windows'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-6
**Area:** platform-gated
**Since:** 2026-06-09
**Ref:** 5f8911b2
**Old status:** fixed
**Summary:** peer module (Unix domain sockets) does not compile on Windows; gated behind cfg(unix)

`platform-gated` · **fixed** · 2026-06-09 · `5f8911b2`
Unix domain sockets have no Windows equivalent here; the module is gated behind `cfg(unix)`.
