---
kind: entry
status: fixed-verified
title: box close under --project prints a git line without -C <main>, so run from a linked worktree it fails; the worktree refusal prints a literal ellipsis for the rest of the command
closed: 2026-11-27
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:005a8613-5cd2-4c5b-8841-ce5e30f918bb'
- '2026-11-27 inbox -> fixed-verified codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: 005a8613-5cd2-4c5b-8841-ce5e30f918bb
severity: low
status_since: 2026-11-27
tool: box close
---

**What happened:** From a linked worktree, `codescout box --project <main> <key> close <entry> done --text reason -` closes the entry in the main checkout and prints `git add -- docs/trackers/.../<entry>.md && git commit -m '...' -- docs/trackers/.../<entry>.md` with no `git -C <main>`. Run in the worktree the line fails (pathspec did not match). `box new --project <main>` prints `git -C <main> add ...` correctly, so the two verbs differ. Also the refusal of `add` and `close` in a worktree prints `codescout box --project <main> <key> add …` with a literal ellipsis, so the agent retypes every flag and the body.

**Measured:** scratch repo with a linked worktree, 2026-11-23, codescout 0.15.0 self-bin.

**Wanted:** every printed git line carries `-C <main>` when `--project` names another checkout; the refusal names the full flags it needs or says that the whole call repeats with `--project <main>` before the key.

## Closed

Fixed by 0e7c463e2 and 9f6938eb5: the commit line of a write verb (now, edit, close, add, end, promote) and of migrate carries git -C <root> when the call runs away from the git root. Verified with a binary built from HEAD in a scratch repo with a linked worktree: now, close and end print git -C <main>. tests: a_commit_line_run_away_from_the_root_names_the_root_in_both_git_words; cli::boxes:: 939 passed. Not reproduced: the refusal that prints a literal ellipsis (box add without --project in a worktree committed in the worktree, no refusal). promote was not run on its own. The gate did not run.
