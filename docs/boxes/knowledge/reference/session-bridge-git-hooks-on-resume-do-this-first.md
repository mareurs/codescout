---
kind: entry
status: in-force
title: 'session-bridge git hooks: On resume, do this first'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

1. (Done.) Gate green, adoption landed as `c998815fb`, worktree and branch removed.
2. Check that the next commit in the shared checkout carries a `Session-Id:` trailer: `git log -1 --format=%B`. If it does not, read the stderr warning of `scripts/prepare-commit-msg-session-id.sh` and run `scripts/sync-session-bridge-hooks.sh --check`.
3. Then go to "Remaining" item 1. Confirm the order with the operator before the claude-plugins merge or the pre-push parity work.
4. Commit any later edit to this memory file by exact name.

**Part of:** [[session-bridge-git-hooks-generic-core-state-todo-updated]]
