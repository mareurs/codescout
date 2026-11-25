---
kind: entry
status: fixed
title: 'WIN-3: three spawn sites unified behind one platform helper'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-3
**Area:** process-spawn
**Since:** 2026-06-09
**Ref:** 8c4c738f
**Old status:** fixed
**Summary:** all 3 run_command spawn sites + BackgroundKillGuard routed through one platform::shell_command_configured; stdin=null default both platforms

`process-spawn` · **fixed** · 2026-06-09 · `8c4c738f`
All three `run_command` spawn sites plus `BackgroundKillGuard` routed through `platform::shell_command_configured`; `stdin=null` by default on both platforms.
