---
kind: entry
status: open
title: 'BL-84: nested-worktree routing compares Windows paths without windows_comparable'
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 2. **Bug:** [[2026-11-22-the-nested-worktree-routing-fix-for-entry-update-and-readme]]

**Next:** Route anchor and candidate through `windows_comparable` and add a string-level unit test with both spellings; do not mark ready without a Windows run.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: The fix is on experiments (src/librarian/tools/mod.rs:466-480), but `descends_without_link` src/librarian/util.rs:271 uses a plain `strip_prefix`; `windows_comparable` is used only in tools/mod.rs:395-526. Inferred, never run on Windows.
