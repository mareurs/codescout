---
kind: entry
status: fixed-verified
title: worktree-remove.sh exits 3 on the session's own claude process and does not say to leave the worktree first
closed: 2026-12-25
created: 2026-12-15
entry_kind: friction
friction_kind: other
log:
- '2026-12-15 inbox created codescout:51591e0b-6238-49fd-9e2d-25dbbe0271a7'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-25 fixing -> fixed-verified codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
session: 51591e0b-6238-49fd-9e2d-25dbbe0271a7
severity: low
status_since: 2026-12-25
tool: worktree-remove.sh
---

A session that entered the worktree with EnterWorktree has its own claude process (cwd in the worktree). scripts/worktree-remove.sh lists it as kind 'other' and exits 3, so --stop cannot clear it. docs/conventions/removing-a-worktree.md step 1 says to activate the main checkout, which does not move the process cwd. The fix that worked: ExitWorktree action=keep, then the script. Remedy: the script, on a holder that is an ancestor claude process, names that step; or the convention step 1 says it. Cost: 2 extra calls.

**Fixed 2026-12-17:** branch `fix/friction-wave-2`, commit 01d901c7d, merged into experiments at d52441f3f. The exit-4 refusal of `--stop` now adds a line that says to leave the worktree first (ExitWorktree action=keep, or cd out) when a blocker is the parent or an ancestor of the script. Case: `case_a_blocker_that_is_the_session_says_to_leave_the_worktree`. Not yet re-measured with scripts/friction-probe.py.

## Now

**Replayed 2026-12-25 at 74c0b89f8: the fix does not cover the case of this entry.** In a throwaway repository, a `bash` with its cwd in the worktree ran `worktree-remove.sh --stop <worktree>` from the main checkout. Exit 4, and the refusal named that bash, but the line "leave the worktree first (ExitWorktree action=keep ...)" was not printed.

**Cause, read in `blockers_of`:** the first branch prints a holder of kind `other` with no mark. Only a stoppable kind gets `(the parent of this script)` or `(an ancestor of this script)`, and `refuse_blockers` prints the advice only when it sees a mark. A session's own process is of kind `other`, so it never gets the advice. The test `case_a_blocker_that_is_the_session_says_to_leave_the_worktree` passes because its fake parent is of kind `cargo`.

**Fix:** test the parent and the ancestry before the kind, and add a case whose parent is of kind `other`. The header comment (exit 4, `after an ancestor that is not of kind other`) changes with it.

## Closed

Fixed by df91f4811 and db8e3d295, merged in b4e6805cc. The parent and the ancestors of the script are marked before their kind is looked at, and exit 3 gives the advice as well as exit 4.

Replayed 2026-12-25 on b4e6805cc with real processes: in a throwaway repository, a `bash` with its cwd in the worktree ran `scripts/worktree-remove.sh <worktree>` from the main checkout, without and with `--stop`. Exit 3 and exit 4, each with the holder marked `(an ancestor of this script)` and "leave the worktree first (ExitWorktree action=keep, or cd out of it)". From outside the worktree the same call removed it, exit 0.
