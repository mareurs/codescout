---
kind: entry
status: fixed-verified
title: edit_file with a relative path writes to the main checkout, not to the worktree I work in; only the wrote_to field shows it
closed: 2026-12-24
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-24 fixing -> fixed-verified codescout:aec19e33-e2e1-4e25-8ae3-886f5f6c76cb'
session: 5096a360-12a5-4ffd-b225-3ed00704000f
severity: med
status_since: 2026-12-24
tool: edit_file
---

**KNOWN (related, closed wontfix):** [[2026-11-22-a-write-to-the-main-checkout-is-refused-with-git-worktrees]]. That entry says a guard refused such a write. On 2026-12-14 no guard fired.

**What happened (2026-12-14):** I worked in `.worktrees/claude-md-trim` and called `edit_file(path="src/prompts/mod.rs", ...)` with the bash `cwd` set to the worktree. The edit went to `<project>/src/prompts/mod.rs`, the main checkout that peers share. The only sign was `"wrote_to": "<project>"` in the answer. I saw it because the test in the worktree would have failed, so I ran `git diff` in both. A peer's uncommitted files sat in the same checkout; my line was the only change in `mod.rs`, so I reversed it by hand.

**Cost:** 2 corrective edits and 2 verification calls, plus a background test run that I had to discard. With a peer editing the same file, it would have cost a lost or mixed edit.

**Why it pulls off the flow:** `run_command` takes `cwd`, so the worktree looks like the working directory. `edit_file` has no `cwd`; the working tree is the active project, which is the main checkout. The rule in `CLAUDE.md` says "work in a linked worktree", and its tools do not follow the worktree by default.

**Finding 2026-12-17 (triage, verified):** the fix below cannot be made in `src/`. `grep -E 'list_roots|roots/list|client_cwd|session_cwd|shell_cwd' src/` finds nothing: the server has no view of the client's shell `cwd`. The one place that sees it is a companion hook (PreToolUse on `edit_file` with a relative path and no `workspace`, when the Bash `cwd` lies in `.worktrees/`). Not filed there yet; needs a decision.

**Merged 2026-12-17:** claude-plugins main at 5a962aef (branch `fix/relative-write-in-worktree`, not pushed); full tests/run-all.sh green in the worktree, 378 companion core tests green on main. Not yet seen live: a refusal in a real session from a `.worktrees/` cwd, and whether the mod host exports CLAUDE_PROJECT_DIR. Built as follows: repository claude-plugins, branch `fix/relative-write-in-worktree`, commit bb11b853 (worktree /home/marius/work/claude/claude-plugins.worktrees/relative-write-guard). `relativeWriteDenyReason` in codescout-companion/hooks/core/edit-guards.mjs refuses a relative path of edit_code, edit_file or create_file when the cwd is a linked worktree, no workspace is pinned and the session's active project (the codescout-active record, else CLAUDE_PROJECT_DIR) is another checkout of the same repository. Six tests in core/edit-guards.test.mjs; 378 companion core tests pass. Unverified: whether the Claude Code mod host exports CLAUDE_PROJECT_DIR to `$.env.get`; if it does not, the guard allows. Waits for a merge into claude-plugins main, which is served live to every session.

**Possible fix (not tried):** when the path is relative, the active project has linked worktrees, and the shell `cwd` of the session is inside one, refuse with the two ways out: pass the absolute worktree path, or `workspace=<worktree>`.

## Closed

Two guards of the companion now cover it: the session whose cwd is a linked worktree (claude-plugins 5a962aef, six tests, not seen live) and the subagent that pins a worktree from the main checkout (afd8c653, 3c423aee, 81eb3852; refused live 2026-12-24). Details: 2026-12-21-edit-file-without-workspace-from-a-subagent-in-a-linked.
