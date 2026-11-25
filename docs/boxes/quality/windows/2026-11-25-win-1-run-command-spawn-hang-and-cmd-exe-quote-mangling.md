---
kind: entry
status: fixed
title: 'WIN-1: run_command spawn hang and cmd.exe quote mangling'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-1
**Area:** process-spawn
**Since:** 2026-06-08
**Ref:** docs/issues/archive/2026-06-08-windows-run-command-child-process-hang.md
**Old status:** fixed
**Summary:** run_command spawn hang + cmd.exe quote mangling (EDR grandchild holds pipe; .arg() MSVC-CRT quoting; inherited stdin REPL block)

`process-spawn` · **fixed** · 2026-06-08 · `docs/issues/archive/2026-06-08-windows-run-command-child-process-hang.md`
An EDR grandchild held the pipe open, `.arg()` applied MSVC-CRT quoting, and inherited stdin blocked on a REPL.
