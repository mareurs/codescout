---
kind: entry
status: fixing
title: worktree-remove.sh exits 3 on the session's own claude process and does not say to leave the worktree first
created: 2026-12-15
entry_kind: friction
friction_kind: other
log:
- '2026-12-15 inbox created codescout:51591e0b-6238-49fd-9e2d-25dbbe0271a7'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: 51591e0b-6238-49fd-9e2d-25dbbe0271a7
severity: low
status_since: 2026-12-17
tool: worktree-remove.sh
---

A session that entered the worktree with EnterWorktree has its own claude process (cwd in the worktree). scripts/worktree-remove.sh lists it as kind 'other' and exits 3, so --stop cannot clear it. docs/conventions/removing-a-worktree.md step 1 says to activate the main checkout, which does not move the process cwd. The fix that worked: ExitWorktree action=keep, then the script. Remedy: the script, on a holder that is an ancestor claude process, names that step; or the convention step 1 says it. Cost: 2 extra calls.

**Fixed 2026-12-17:** branch `fix/friction-wave-2`, commit 01d901c7d, merged into experiments at d52441f3f. The exit-4 refusal of `--stop` now adds a line that says to leave the worktree first (ExitWorktree action=keep, or cd out) when a blocker is the parent or an ancestor of the script. Case: `case_a_blocker_that_is_the_session_says_to_leave_the_worktree`. Not yet re-measured with scripts/friction-probe.py.
