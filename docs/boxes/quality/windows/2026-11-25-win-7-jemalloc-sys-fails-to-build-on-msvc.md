---
kind: entry
status: fixed
title: 'WIN-7: jemalloc-sys fails to build on MSVC'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-7
**Area:** platform-gated
**Since:** 2026-05-24
**Ref:** docs/issues/archive/2026-05-24-ci-windows-jemalloc-build-fail.md
**Old status:** fixed
**Summary:** tikv-jemalloc-sys fails to build on Windows MSVC; gated as cfg(unix) target dep

`platform-gated` · **fixed** · 2026-05-24 · `docs/issues/archive/2026-05-24-ci-windows-jemalloc-build-fail.md`
`tikv-jemalloc-sys` is now a `cfg(unix)` target dependency.
