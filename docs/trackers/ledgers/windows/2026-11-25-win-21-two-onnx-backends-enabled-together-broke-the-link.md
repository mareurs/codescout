---
kind: entry
status: fixed
title: 'WIN-21: two ONNX backends enabled together broke the link'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-21
**Area:** build-install
**Since:** 2026-06-12
**Ref:** vdi-windows 9cba50cb
**Old status:** fixed
**Summary:** local-embed + local-embed-dynamic are mutually-exclusive ONNX backends (static-link vs dlopen); enabling both handed `ort` conflicting features → cryptic link error. Added cfg(all(...)) compile_error! guard (Linux-verified)

`build-install` · **fixed** · 2026-06-12 · `vdi-windows 9cba50cb`
`local-embed` (static) and `local-embed-dynamic` (dlopen) are mutually exclusive; enabling both handed `ort` conflicting features. A `cfg(all(...))` `compile_error!` now says so.
