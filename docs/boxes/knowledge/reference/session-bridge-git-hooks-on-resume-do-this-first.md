---
kind: entry
status: dropped
title: 'session-bridge git hooks: On resume, do this first'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

1. (Done.) Gate green, adoption landed as `c998815fb`, worktree and branch removed.
2. Check that the next commit in the shared checkout carries a `Session-Id:` trailer: `git log -1 --format=%B`. If it does not, read the stderr warning of `scripts/prepare-commit-msg-session-id.sh` and run `scripts/sync-session-bridge-hooks.sh --check`.
3. Then go to "Remaining" item 1. Confirm the order with the operator before the claude-plugins merge or the pre-push parity work.
4. Commit any later edit to this memory file by exact name.

**Part of:** [[session-bridge-git-hooks-generic-core-state-todo-updated]]

## Closed

Archived 2026-12-14 at the operator's word. The work is finished: trailer adoption landed as c998815fb, the claude-plugins side is merged, the operator kept codescout's own pre-push guard (2026-11-17), and the last three commits carry a Session-Id trailer (checked 2026-12-14). The three open questions for the maintainer are filed in runtime/residuals (entry 2026-12-14-session-bridge-git-hooks-three-questions-for-the-maintainer).
