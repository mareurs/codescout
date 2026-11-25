---
kind: entry
status: fixed
title: 'WIN-23: unix-only test helpers broke the gnu warning-clean build'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-23
**Area:** test-portability
**Since:** 2026-06-12
**Ref:** vdi-windows 8632093b
**Old status:** fixed
**Summary:** 7 unix-only test helpers (uri_to_path / BUFFER_QUERY_INLINE_CAP / CountingSink / Ordering imports, project_ctx_with_progress, 2 symlink-test tempdir+link vars, agent_security_config) were live on unix but unused when test code compiles for windows-gnu (their consumers are all #[cfg(unix)] tests); gated #[cfg(unix)] / cfg(all(test,unix)) so the gnu `cargo test` compile is warning-clean — unblocks a -D-warnings gnu CI gate. Surfaced by scripts/build-windows.sh; Linux gate unchanged

`test-portability` · **fixed** · 2026-06-12 · `vdi-windows 8632093b`
Seven helpers were live on unix but unused when test code compiles for windows-gnu, because every consumer is a `#[cfg(unix)]` test. Gating them unblocks a `-D warnings` gnu gate.
