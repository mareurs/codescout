---
kind: entry
status: done
title: 'BL-11: context and workspace_state_at never dedup the worktree overlay'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-11
**Task:** `context`/`workspace_state_at`/`link_scan` never dedup the worktree overlay
**Status:** done
**Phase:** 2
**Bug:** [[2026-08-15-context-and-state-at-never-dedup-the-worktree-overlay]]
**Next:** Fixed + archived 2026-08-16. Both halves measured by mutation; C2 (foreign shadow rows leaking into a MAIN-checkout query) was not in the report. link_scan was a third undeduped caller the report never named.

### BL-11 — context and workspace_state_at never dedup the worktree overlay
**done**
