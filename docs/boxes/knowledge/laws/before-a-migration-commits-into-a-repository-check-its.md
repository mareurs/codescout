---
kind: entry
status: in-force
title: Before a migration commits into a repository, check its branch against the upstream, and the branch name again at commit time
created: 2026-12-06
entry_kind: law
log:
- '2026-12-06 new created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-20 new -> in-force codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-03-20
status_since: 2026-12-20
---

**Rule:** Right before a migration, export or bulk rewrite that commits into a repository, run `git fetch` and `git rev-list --left-right --count @{u}...HEAD`, and refuse a branch that is behind its upstream; a clean tree is not enough. Right before the commit, run `git branch --show-current` again, because another session may switch the checkout. `git reset --keep` removes such a commit without touching the user's uncommitted files.

**Applies when:** a session commits a generated change (a migration, an export, a bulk rewrite) into a repository that other sessions or the operator also use.

**Because:** in the O2 migration run (2026-12-05) the ie-pal-engine export landed on a local `dev` 108 commits behind `origin/dev` and had to be redone (`ie-pal-engine:2142f98`); in report-poc a session switched the branch between the check and the commit, so the export landed on `fix/approved-draft-guard`.

**Promoted from:** [[2026-12-06-before-an-export-check-the-branch-against-its-upstream-and]]
