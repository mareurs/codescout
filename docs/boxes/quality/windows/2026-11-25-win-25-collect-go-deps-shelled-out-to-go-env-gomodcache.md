---
kind: entry
status: fixed
title: 'WIN-25: collect_go_deps shelled out to go env GOMODCACHE'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-25
**Area:** process-spawn
**Since:** 2026-06-15
**Ref:** vdi-windows 13534cbd
**Old status:** fixed
**Summary:** `collect_go_deps` shelled out to `go env GOMODCACHE` (blocking `.output()`, no timeout → EDR CreateProcessW hang, same class as WIN-14/WIN-24). `go` has no library binding, so GOMODCACHE is re-derived from the environment via a pure `go_mod_cache_from()` (GOMODCACHE → GOPATH/pkg/mod → `<home>/go/pkg/mod`, home via platform::home_dir()); a `go env -w`-only override degrades to source-not-found, never hangs. 5-case pure unit test on the Linux gate. Same Snow Lion review pass as WIN-24

`process-spawn` · **fixed** · 2026-06-15 · `vdi-windows 13534cbd`
Same class again, and `go` has no library binding — so GOMODCACHE is re-derived purely from the environment, degrading to source-not-found rather than hanging when only `go env -w` set it.
