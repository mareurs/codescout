---
kind: entry
status: inbox
title: edit_file without workspace from a subagent in a linked worktree still writes into the main checkout (recurred twice in one plan run, 2026-12-21)
created: 2026-12-21
entry_kind: friction
friction_kind: other
log:
- '2026-12-21 inbox created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
session: 097928bc-cddd-4b86-94ea-4b1edcde9ae7
severity: low
status_since: 2026-12-21
tool: edit_file
---

Recurrence of 2026-12-14-edit-file-with-a-relative-path-writes-to-the-main-checkout (status fixing). Two Sonnet implementer subagents, each working in a linked worktree (`<repo>/.worktrees/<name>`), called codescout edit_file with a relative path and no `workspace` pin; both edits landed in the main checkout's copy of the same file. Both noticed it in `git status` and reverted it; one reverted with `git checkout -- <file>` in the shared main checkout, which would have discarded a peer's uncommitted edit of that file. Workaround in use: every dispatch now says "pass workspace=<worktree> on every codescout edit or write call". The fix merged on 2026-12-17 does not cover this path, or is not in the running build.
