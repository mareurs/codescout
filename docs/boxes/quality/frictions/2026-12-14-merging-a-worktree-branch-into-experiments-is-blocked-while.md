---
kind: entry
status: wontfix
title: Merging a worktree branch into experiments is blocked while another session holds a staged path in the shared index; no documented route
closed: 2026-12-20
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:83f69e80-d732-4bda-b086-0ade997e270e'
- '2026-12-20 inbox -> wontfix codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 83f69e80-d732-4bda-b086-0ade997e270e
severity: low
status_since: 2026-12-20
tool: git
---

No detail given.

## Closed

Not reproduced; the body is 'No detail given'. docs/RELEASE.md:370-381 documents the route (rebase, then `git merge --ff-only`) and predates the entry; no hook blocks a merge (the hooks are pre-commit, prepare-commit-msg, pre-push, post-index-change). Replay: `merge --ff-only` succeeded with an unrelated staged path and git itself refused with an overlapping one. Re-open with the raw refusal text.
