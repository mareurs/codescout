---
kind: entry
status: fixed-verified
title: edit_file without workspace from a subagent in a linked worktree still writes into the main checkout (recurred twice in one plan run, 2026-12-21)
closed: 2026-12-24
created: 2026-12-21
entry_kind: friction
friction_kind: other
log:
- '2026-12-21 inbox created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
- '2026-12-24 inbox -> fixed-verified codescout:aec19e33-e2e1-4e25-8ae3-886f5f6c76cb'
session: 097928bc-cddd-4b86-94ea-4b1edcde9ae7
severity: low
status_since: 2026-12-24
tool: edit_file
---

Recurrence of 2026-12-14-edit-file-with-a-relative-path-writes-to-the-main-checkout (status fixing). Two Sonnet implementer subagents, each working in a linked worktree (`<repo>/.worktrees/<name>`), called codescout edit_file with a relative path and no `workspace` pin; both edits landed in the main checkout's copy of the same file. Both noticed it in `git status` and reverted it; one reverted with `git checkout -- <file>` in the shared main checkout, which would have discarded a peer's uncommitted edit of that file. Workaround in use: every dispatch now says "pass workspace=<worktree> on every codescout edit or write call". The fix merged on 2026-12-17 does not cover this path, or is not in the running build.

## Closed

Cause: such a subagent keeps the cwd of the main checkout, so the guard of 2026-12-17, which reads the cwd, never acted; one forgotten `workspace=` then wrote to the main checkout. Transcripts since 2026-12-02, each agent counted once: 320 subagents pinned a linked worktree, 18 of them sent 22 relative writes without the pin, all meant for the worktree, 10 changed the wrong checkout.

Fix, claude-plugins local main: afd8c653 (patch-id 1c1b235b59587e8edab5b4e6661c178d7e1084ab), 3c423aee (patch-id d25645ef5df487807f9f67a2e33a596825b0b346), 81eb3852 (patch-id a41fe079ac0a5918a53eb50cc224ec3242ef99b9). The companion keeps the last `workspace=` of each subagent and refuses the unpinned relative write with the value to pass.

Checked live 2026-12-24 (Claude Code 2.1.357, throwaway repository): a subagent activated the main checkout, pinned the worktree once, then edited without the pin: refused, the main checkout unchanged; the pinned edit landed in the worktree. A session open before the merge needs `/reload-plugins`.

Not covered: a path given as `file_path`, an unpinned `run_command` that writes, a session whose project is another linked worktree.
