---
kind: entry
status: promoted
title: before an export, check the branch against its upstream and check it again at commit time, not only that the tree is clean
closed: 2026-12-06
created: 2026-12-06
entry_kind: lesson
log:
- '2026-12-06 open created codescout:3b34d05e-1eab-45a3-8e7b-ff91ac1b4237'
- '2026-12-06 open -> promoted codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-12-06
---

**What happened:** In the O2 run the first ie-pal-engine export landed on a local `dev` 108 commits behind `origin/dev`; it was redone by saving a backup branch, `git reset --keep`, rebasing the operator's four commits onto `origin/dev` and exporting again (`ie-pal-engine:2142f98`). In report-poc the operator's session switched the branch between the check and the commit, so the export landed on `fix/approved-draft-guard`.

**Lesson:** Right before `cutover export`, run `git fetch` and `git rev-list --left-right --count @{u}...HEAD`; refuse a branch that is behind. Right before the commit, check `git branch --show-current` again, because another session may move the checkout. `git reset --keep` removes an export commit without touching the user's uncommitted files.

## Closed

**Promoted to:** [[before-a-migration-commits-into-a-repository-check-its]]
