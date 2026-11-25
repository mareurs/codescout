---
kind: entry
status: mitigated
title: 'WIN-10: the running .exe is locked during rebuild'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 mitigated created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-10
**Area:** build-install
**Since:** 2026-06-08
**Ref:** CLAUDE.md
**Old status:** mitigated
**Summary:** running .exe is locked during rebuild; no ~/.cargo symlink on Windows; workflow = move exe aside, background rebuild, /mcp reload

`build-install` · **mitigated** · 2026-06-08 · `CLAUDE.md`
No `~/.cargo` symlink on Windows either; the workflow is move the exe aside, rebuild in the background, `/mcp` reload.
