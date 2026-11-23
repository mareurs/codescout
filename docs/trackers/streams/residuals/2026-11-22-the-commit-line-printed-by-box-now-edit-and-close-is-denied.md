---
kind: entry
status: dropped
title: The commit line printed by box now, edit and close is denied by the git-worktree-guard when pasted into a Claude Code Bash call
closed: 2026-11-23
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
- '2026-11-23 open -> dropped codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-23
---

**Open.** `now`, `edit` and `close` print `git add -- <path> && git commit -m <msg> -- <path>` (built by `commit_line` in `src/cli/boxes/write.rs`). Pasted into a Claude Code Bash call from the main checkout, the line is denied: `git-worktree-guard.mjs` of the companion plugin (`hooks.json`, matcher `Bash`) triggers on `git commit` (also push, `reset --hard`, rebase, merge and `checkout -b`) when the repository has two or more worktrees, unless the command has an exact `cd <path>` segment or `git -C <root>`. The run of Task 10 Step 5 used the `run_command` tool, which the guard does not see.

Options, none chosen:

- The verbs print `git -C <root> commit …`. Untested: `scripts/post-index-change-stage-log.sh` (`names_path`) must still attribute the path to the session.
- The agent adds `cd <root> && ` before the line.
- The plugin exempts this form (a change in `../claude-plugins/codescout-companion/`).

What would close it: the operator picks one, and a test or a note records that a pasted line commits under a Claude Code Bash call in a checkout with two worktrees.

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`, Ruling 31.

## Closed

Dropped on 2026-11-23: the denial is real by the guard's code but has not happened in any recorded session. Read: git-worktree-guard.mjs denies a bare `git commit` segment in a Bash call when the repository has two or more worktrees, unless the command has `git -C <path>` or a `cd <path>` segment; `git -C <root> commit` passes because TRIGGER needs the text `git commit`. Measured: a scan of the session transcripts of all four profiles for this repository, counting only guard denials that came back as tool results (scratch script, not kept), found about 126 denied commit segments, all of them the agents' own commits (`git commit -F`, heredocs, `-m "$(cat ...)"`), and none with the shape of a box line (`git commit -m <message> -- docs/trackers/...`). Blind spots: the box commit lines are two days old, the window is short, and agents here mostly run them through run_command, which the guard does not see. Reopen when one denial of that shape appears in a transcript. The fix then is the verbs printing `git -C <root> add -- <path> && git -C <root> commit ...` (record.rs commit_line, promote.rs, end.rs commit_lines and about 50 exact-string tests); post-index-change-stage-log.sh staging_op already skips the value of -C, so attribution stays correct.
