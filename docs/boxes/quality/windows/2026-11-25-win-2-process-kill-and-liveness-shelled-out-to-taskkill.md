---
kind: entry
status: fixed
title: 'WIN-2: process kill and liveness shelled out to taskkill/tasklist'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-2
**Area:** process-spawn
**Since:** 2026-06-09
**Ref:** 9de846d4
**Old status:** fixed
**Summary:** process kill/liveness shelled out to taskkill/tasklist (spawn under EDR); now Win32 OpenProcess/TerminateProcess/GetExitCodeProcess

`process-spawn` · **fixed** · 2026-06-09 · `9de846d4`
Spawning under EDR to ask about a process; now Win32 `OpenProcess`/`TerminateProcess`/`GetExitCodeProcess`.
