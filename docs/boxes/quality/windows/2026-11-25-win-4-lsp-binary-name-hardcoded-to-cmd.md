---
kind: entry
status: fixed
title: 'WIN-4: LSP binary name hardcoded to .cmd'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-4
**Area:** lsp
**Since:** 2026-06-06
**Ref:** docs/issues/archive/2026-06-06-windows-lsp-binary-hardcoded-cmd-extension.md
**Old status:** fixed
**Summary:** LSP binary name hardcoded .cmd (npm shim only); now PATH-probes .cmd/.exe/.bat

`lsp` · **fixed** · 2026-06-06 · `docs/issues/archive/2026-06-06-windows-lsp-binary-hardcoded-cmd-extension.md`
The `.cmd` assumption held only for npm shims; the resolver now PATH-probes `.cmd`/`.exe`/`.bat`.
