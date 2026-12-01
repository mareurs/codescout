---
kind: entry
status: inbox
title: 'box-commit: a pathspec commit is refused for a file the committer wrote, with no hint to `git add` first'
tags:
- commit-hook
created: 2026-12-01
entry_kind: friction
friction_kind: other
log:
- '2026-12-01 inbox created codescout:anonymous'
severity: low
status_since: 2026-12-01
tool: git
---

**What happened:** `git commit -F msg -- <6 own files>` failed the hook "refuse a pathspec commit carrying unstaged content". The fix was `git add -- <files>`, check the index, then `git commit -F msg`. The refusal text lists six rules before it names that step.

**Worth keeping:** Lead the refusal with the one-line fix for the common case: own files, empty index.
