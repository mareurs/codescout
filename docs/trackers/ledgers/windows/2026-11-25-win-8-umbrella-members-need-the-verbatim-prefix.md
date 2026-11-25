---
kind: entry
status: mitigated
title: 'WIN-8: umbrella members need the verbatim `\\?\` prefix'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 mitigated created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-8
**Area:** path-handling
**Since:** 2026-06-08
**Ref:** %APPDATA%\librarian\workspace.toml
**Old status:** mitigated
**Summary:** librarian umbrella members need verbatim \\?\ prefix on Windows (canonicalize().starts_with); workspace.toml written with verbatim + plain fallbacks

`path-handling` · **mitigated** · 2026-06-08 · `%APPDATA%\librarian\workspace.toml`
`canonicalize().starts_with` compares prefixed paths, so `workspace.toml` is written with verbatim *and* plain fallbacks.
