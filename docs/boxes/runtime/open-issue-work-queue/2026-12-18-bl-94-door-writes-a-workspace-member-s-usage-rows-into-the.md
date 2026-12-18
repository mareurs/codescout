---
kind: entry
status: open
title: 'BL-94: door writes a workspace member''s usage rows into the enclosing project: decide the root'
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 3. **Bug:** [[2026-11-22-the-door-and-codescout-py-write-a-workspace-member-s-rows]]

**Next:** Decide between the entry's two directions (the door adopts the server's root notion, or it keeps its db and records the member in `project_root`); the write-lock root is a separate decision.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: `roots_of` src/usage/door.rs:357 takes `lock_root(project)` (src/cli/write_lock.rs:47) as both project root and database root. Mechanism read, not run.
