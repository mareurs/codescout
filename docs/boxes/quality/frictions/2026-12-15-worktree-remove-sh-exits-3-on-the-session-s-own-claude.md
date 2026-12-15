---
kind: entry
status: inbox
title: worktree-remove.sh exits 3 on the session's own claude process and does not say to leave the worktree first
created: 2026-12-15
entry_kind: friction
friction_kind: other
log:
- '2026-12-15 inbox created codescout:51591e0b-6238-49fd-9e2d-25dbbe0271a7'
session: 51591e0b-6238-49fd-9e2d-25dbbe0271a7
severity: low
status_since: 2026-12-15
tool: worktree-remove.sh
---

A session that entered the worktree with EnterWorktree has its own claude process (cwd in the worktree). scripts/worktree-remove.sh lists it as kind 'other' and exits 3, so --stop cannot clear it. docs/conventions/removing-a-worktree.md step 1 says to activate the main checkout, which does not move the process cwd. The fix that worked: ExitWorktree action=keep, then the script. Remedy: the script, on a holder that is an ancestor claude process, names that step; or the convention step 1 says it. Cost: 2 extra calls.
