---
kind: entry
status: fixed
title: 'WIN-19: .cmd preferred over .exe forced a cmd.exe shim'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-19
**Area:** lsp
**Since:** 2026-06-12
**Ref:** vdi-windows 9cba50cb, 368aa9df
**Old status:** fixed
**Summary:** lsp_binary_name preferred `.cmd` over `.exe` when both on PATH → forced an implicit cmd.exe shim spawn (WIN-1 EDR grandchild hazard); now probes `.exe` first. Resolution logic + 5 tests moved to platform::mod (368aa9df) so they run on the Linux gate (lib 2685→2690), not just Windows

`lsp` · **fixed** · 2026-06-12 · `vdi-windows 9cba50cb`, `368aa9df`
Which re-opened WIN-1's EDR grandchild hazard; `.exe` is probed first now, and the logic plus five tests moved to `platform::mod` so they run on the Linux gate rather than only on Windows.
