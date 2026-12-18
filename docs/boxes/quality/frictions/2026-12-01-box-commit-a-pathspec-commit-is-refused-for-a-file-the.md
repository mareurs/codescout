---
kind: entry
status: fixed-verified
title: 'box-commit: a pathspec commit is refused for a file the committer wrote, with no hint to `git add` first'
tags:
- commit-hook
closed: 2026-12-18
created: 2026-12-01
entry_kind: friction
friction_kind: other
log:
- '2026-12-01 inbox created codescout:anonymous'
- '2026-12-18 inbox -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
severity: low
status_since: 2026-12-18
tool: git
---

**What happened:** `git commit -F msg -- <6 own files>` failed the hook "refuse a pathspec commit carrying unstaged content". The fix was `git add -- <files>`, check the index, then `git commit -F msg`. The refusal text lists six rules before it names that step.

**Worth keeping:** Lead the refusal with the one-line fix for the common case: own files, empty index.

## Now

2026-12-08: Reproduced the refusal with a real pathspec commit in an isolated Git repository. The message now leads with the conditional `git add -- <paths>` remedy, asks for a staged-diff review, and names the same pathspec commit form for the retry. A real commit of a path containing a space was refused before staging and succeeded after staging. `tests/hooks-discrimination.sh` checks that the remedy precedes the path list and that the recovery steps show a pathspec commit. The entry remains in the inbox pending measurement of recovery in live sessions.

## Closed

Re-measured 2026-12-18: fix 3b7fd8ee2 is an ancestor of experiments and installed bb40a5ffc. Replay: tests/hooks-discrimination.sh (throwaway repos) passes the case.
