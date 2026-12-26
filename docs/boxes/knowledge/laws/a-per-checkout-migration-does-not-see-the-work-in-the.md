---
kind: entry
status: in-force
title: 'A per-checkout migration does not see the work in the repository''s linked worktrees: list them first'
created: 2026-12-06
entry_kind: law
log:
- '2026-12-06 new created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-20 new -> in-force codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-03-20
status_since: 2026-12-20
---

**Rule:** Before a migration that rewrites one checkout (`codescout box migrate`, `codescout trackers apply`, a bulk rename or citation rewrite), run `git worktree list` and check each linked worktree, Codex worktrees under `~/.codex/worktrees/` included, for unmerged commits and uncommitted files the migration would touch. Merge or recover that work first, or migrate the worktree too. Do not remove a worktree that holds unmerged commits without its owner.

**Applies when:** a migration, export or bulk rewrite runs in the main checkout of a repository where other sessions work in linked worktrees.

**Because:** a session in a linked worktree writes its files and commits there, and a migration reads only its own checkout. In the O2 migration run (2026-12-05) the main export of report-poc missed 15 notes that a session in a Codex worktree had written; an audit of the five worktrees found them later.

**Promoted from:** [[2026-12-06-a-session-in-a-linked-worktree-writes-catalog-state-under]]
