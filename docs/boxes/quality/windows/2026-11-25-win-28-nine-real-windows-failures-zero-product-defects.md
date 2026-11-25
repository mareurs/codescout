---
kind: entry
status: fixed
title: 'WIN-28: nine real-Windows failures, zero product defects'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-28
**Area:** test-portability
**Since:** 2026-08-06
**Ref:** docs/issues/archive/2026-08-06-windows-doctor-rehome-and-index-lock-tests-fail.md
**Old status:** fixed
**Summary:** nine real-Windows (MSVC) lib failures on `experiments`: 7 in `librarian::tools::doctor` (catalog rehome + prune_missing), `librarian::util::like_escape_idiom_is_not_inlined_outside_helper`, `retrieval::index_lock::lock_path_is_not_sited_in_bare_temp_dir`. Three root causes, **zero product defects**: (a) POSIX-shaped absolute literals — `"/gone/old"` is not absolute on Windows, so `validate_rehome_request`'s gate rejected the fixture and `derive_dead_roots` skipped the row *by design*; (b) mixed-separator expectation vs OS-shaped `CARGO_MANIFEST_DIR`; (c) a Unix-only siting assertion — `per_user_runtime_dir()` returns bare `temp_dir()` on Windows deliberately, since `%LOCALAPPDATA%\Temp` is already per-user. Fixed by a `dead_root(tag)` fixture helper, `RepoPath` normalisation on both sides of two comparisons, `#[cfg(unix)]` scoping plus a new platform-independent replacement assertion, and a 4× Windows LSP-indexing budget. Verified CI run `31098286970`: windows/default **3283 passed 0 failed**, all three windows cells green.

`test-portability` · **fixed** · 2026-08-06 · `docs/issues/archive/2026-08-06-windows-doctor-rehome-and-index-lock-tests-fail.md`
Three root causes, all test-side: POSIX-shaped absolute literals that are not absolute on Windows, a mixed-separator expectation against an OS-shaped `CARGO_MANIFEST_DIR`, and a Unix-only siting assertion. CI run `31098286970` — 3283 passed, 0 failed.
