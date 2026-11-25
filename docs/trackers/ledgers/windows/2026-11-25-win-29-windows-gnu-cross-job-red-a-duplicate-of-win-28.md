---
kind: entry
status: fixed
title: 'WIN-29: windows-gnu cross job red, a duplicate of WIN-28'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-29
**Area:** ci
**Since:** 2026-08-06
**Ref:** docs/issues/archive/2026-08-06-windows-gnu-cross-job-red-undiagnosed.md
**Old status:** fixed
**Summary:** `Windows-gnu cross (MinGW + wine)` red and undiagnosed — closed as a **duplicate of WIN-28**, confirmed twice: its failing-test set was byte-identical to `Test (windows-latest / default)`'s nine, and it went green from the same nine fixture fixes with no MinGW- or wine-specific change. No cross-target defect exists. Reopen only if the cross job ever fails a test `windows-latest` passes.

`ci` · **fixed** · 2026-08-06 · `docs/issues/archive/2026-08-06-windows-gnu-cross-job-red-undiagnosed.md`
Confirmed twice: byte-identical failing set to the `windows-latest` nine, and green from the same fixture fixes with no MinGW- or wine-specific change. Reopen only if the cross job fails a test `windows-latest` passes.
