---
kind: entry
status: fixed
title: 'WIN-24: legibility_scan''s git_head shelled out to git rev-parse'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-24
**Area:** process-spawn
**Since:** 2026-06-15
**Ref:** vdi-windows f22ed192
**Old status:** fixed
**Summary:** legibility_scan `git_head` shelled out to `git -C <root> rev-parse HEAD` (unbounded `.output()`, no timeout → same EDR CreateProcessW hang class as WIN-14); the git-spawn-elimination law reached `resolve_head_sha` (WIN-14) but not this sibling. Now libgit2 `revparse_single("HEAD").id().to_string()`, mirroring `resolve_head_sha` + `probe_has_git_remote`. Found by an architecture review's whole-tree spawn-grep (Snow Lion). Host + windows-gnu check, clippy -D warnings, 19 legibility tests clean

`process-spawn` · **fixed** · 2026-06-15 · `vdi-windows f22ed192`
The same unbounded-`.output()` EDR hang class as WIN-14 — the git-spawn-elimination law reached `resolve_head_sha` and not this sibling. Found by an architecture review's whole-tree spawn grep, which is the lesson: a law applied by hand leaves the call sites nobody swept.
