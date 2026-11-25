---
kind: entry
status: fixed
title: 'WIN-17: clippy -D warnings red from cfg(unix)-gated dead code'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-17
**Area:** test-portability
**Since:** 2026-06-09
**Ref:** 2f6e35c3 (experiments)
**Old status:** fixed
**Summary:** cargo clippy -D warnings failed on Windows: cfg(unix)-gated peer + mux left is_codescout_kotlin_home + 5 peer-serve CodeScoutServer methods + parse_env_kv dead; plus missing_const_for_thread_local FP (clippy 1.96); annotated cfg_attr(not(unix), allow(dead_code)) + scoped allow

`test-portability` · **fixed** · 2026-06-09 · `2f6e35c3` (experiments)
Gating `peer` and `mux` left `is_codescout_kotlin_home`, five peer-serve methods and `parse_env_kv` dead, plus a `missing_const_for_thread_local` false positive in clippy 1.96.
