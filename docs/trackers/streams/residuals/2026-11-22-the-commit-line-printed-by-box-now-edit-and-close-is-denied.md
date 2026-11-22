---
kind: entry
status: open
title: The commit line printed by box now, edit and close is denied by the git-worktree-guard when pasted into a Claude Code Bash call
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-22
---

**Open.** `now`, `edit` and `close` print `git add -- <path> && git commit -m <msg> -- <path>` (built by `commit_line` in `src/cli/boxes/write.rs`). Pasted into a Claude Code Bash call from the main checkout, the line is denied: `git-worktree-guard.mjs` of the companion plugin (`hooks.json`, matcher `Bash`) triggers on `git commit` (also push, `reset --hard`, rebase, merge and `checkout -b`) when the repository has two or more worktrees, unless the command has an exact `cd <path>` segment or `git -C <root>`. The run of Task 10 Step 5 used the `run_command` tool, which the guard does not see.

Options, none chosen:

- The verbs print `git -C <root> commit …`. Untested: `scripts/post-index-change-stage-log.sh` (`names_path`) must still attribute the path to the session.
- The agent adds `cd <root> && ` before the line.
- The plugin exempts this form (a change in `../claude-plugins/codescout-companion/`).

What would close it: the operator picks one, and a test or a note records that a pasted line commits under a Claude Code Bash call in a checkout with two worktrees.

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`, Ruling 31.
