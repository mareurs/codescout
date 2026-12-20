---
kind: entry
status: fixed-verified
title: 'A --project write says ''pending: committed at the end of the turn'', but no flush ran at the end of the turns; the entries stayed untracked'
closed: 2026-12-20
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:9d56d5a3-7ff3-49d2-aed8-b677b149a1e1'
- '2026-12-20 inbox -> fixed-verified codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 9d56d5a3-7ff3-49d2-aed8-b677b149a1e1
severity: low
status_since: 2026-12-20
tool: codescout box
---

Reproduction: from a sibling repository's checkout, `codescout box --project <codescout> frictions note ...` (3 notes) and `codescout box quality/frictions edit <key> --old ... --new ...` run with cwd in codescout: each answered "pending: committed at the end of the turn (codescout box flush)". Several turns later `git status` in codescout showed the 3 new files untracked and the edit uncommitted; `codescout box --project <codescout> flush` then committed all 4 at once. The session believed they were filed; a close-out check caught it. Expected: either the end-of-turn flush runs for writes into another project, or the answer says to run the flush by hand.


## Evidence (auto)

- row 650791 · call:box runtime/open-issue-work-queue/edit · - · 2026-12-18 15:42:21.689 · exit code 2: `old` and `new` change the body, `title`, `fields` and `status` change the frontmatter; give one kind of change per call
- row 650790 · call:box runtime/open-issue-work-queue/edit · - · 2026-12-18 15:42:17.588 · exit code 2: the entry cannot be updated: status "blocked" takes no revisit_by date or revisit_when event, remove it, because no status of this collection is blocked or deferred, the classes that take
- row 650788 · call:box runtime/open-issue-work-queue/block · - · 2026-12-18 15:42:12.254 · exit code 2: box runtime/open-issue-work-queue has no verb "block"; its verbs: none; core verbs: add, check, close, decisions, edit, end, find, help, list, now, promote, reaffirm, show, supersede, tim

## Closed

Fixed (read at the bytes of HEAD 523642634, 2026-12-21) by e7f21475e and 7174b1d4b: a write with `--project <other repository>` now prints the flush to run (`codescout box --project <root> flush`; `foreign_project` and `with_foreign_pending`, src/cli/boxes/mod.rs:287-325); test `a_project_write_into_another_repository_names_the_flush_to_run` (mod.rs:2053). Residual: no hook flushes another repository; the answer only tells the caller.
