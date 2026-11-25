---
kind: entry
status: fixed
title: 'WIN-14: resolve_head_sha shelled out to git rev-parse'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-14
**Area:** process-spawn
**Since:** 2026-06-09
**Ref:** bcc712ae (experiments)
**Old status:** fixed
**Summary:** resolve_head_sha shelled out to `git rev-parse --short HEAD` at every project activation (unbounded .output(), no timeout → EDR hang risk); now libgit2 revparse_single().short_id() like sibling probe_has_git_remote

`process-spawn` · **fixed** · 2026-06-09 · `bcc712ae` (experiments)
An unbounded `.output()` with no timeout at every project activation — EDR hang risk; now libgit2 `revparse_single().short_id()`, like its sibling `probe_has_git_remote`.
