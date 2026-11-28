---
kind: entry
status: done-archived
title: 'BL-35: guard_worktree_write is dead code in production'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-35
**Task:** guard_worktree_write is dead code in production — the startup cwd fallback sets the flag it gates on
**Status:** done-archived
**Phase:** 2
**Bug:** [[2026-08-16-worktree-write-guard-is-dead-code-in-production]]
**Next:** Fixed 2026-08-17: swapped the gate to is_project_chosen_this_session (option 1), per maintainer's call. Three regression tests added; bug archived.

### BL-35 — guard_worktree_write is dead code in production
**done** — the startup-cwd fallback sets the very flag it gates on.
