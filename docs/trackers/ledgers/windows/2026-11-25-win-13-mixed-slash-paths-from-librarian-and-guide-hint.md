---
kind: entry
status: mitigated
title: 'WIN-13: mixed-slash paths from librarian and guide_hint'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 mitigated created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-13
**Area:** path-handling
**Since:** 2026-05-24
**Ref:** docs/issues/archive/2026-05-24-ci-windows-default-feature-failures.md
**Old status:** mitigated
**Summary:** librarian + guide_hint emitted mixed-slash paths on Windows (18 historical test failures)

`path-handling` · **mitigated** · 2026-05-24 · `docs/issues/archive/2026-05-24-ci-windows-default-feature-failures.md`
18 historical test failures traced to one spelling inconsistency — the same class WIN-34 later hit in the catalog.
