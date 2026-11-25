---
kind: entry
status: fixed
title: 'WIN-20: temp files leaked on the spawn-error path'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-20
**Area:** process-spawn
**Since:** 2026-06-12
**Ref:** docs/issues/archive/2026-06-12-windows-runcmd-tempfile-leak-spawn-error.md
**Old status:** fixed
**Summary:** run_command_inner Windows foreground arm leaked out/err temp files on the spawn-error path (TmpfileGuards built inside the future; an early `?` from spawn() orphaned the `.keep()`d files in %TEMP%); guards now created before spawn + moved in

`process-spawn` · **fixed** · 2026-06-12 · `docs/issues/archive/2026-06-12-windows-runcmd-tempfile-leak-spawn-error.md`
`TmpfileGuard`s were built inside the future, so an early `?` from `spawn()` orphaned the `.keep()`d files in `%TEMP%`; guards are now created before the spawn and moved in.
