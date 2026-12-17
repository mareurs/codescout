---
kind: entry
status: done
title: edit_file in the main checkout is blocked by worktree detection until workspace is passed on each call
closed: 2026-12-17
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened:** with 30 linked worktrees, `edit_file` on `docs/...` refuses with "Write blocked: git worktrees detected but workspace(action='activate') has not been called", and prints the whole list of worktrees. Passing `workspace="<abs root>"` on each call fixes it. The error text is about 3 KB for a one-line edit.

**Wanted:** a one-line refusal that names the fix, with the worktree list on request.

## Closed

Swept 2026-12-17. The worktree write guard was removed (99c43a10b).
