---
kind: entry
status: blocked
title: A tracker that holds no records has no documented way to migrate
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
- '2026-12-17 open -> blocked codescout:post-release-d16'
- '2026-12-18 edited:revisit_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 edited:revisit_when codescout:53442150-b8fe-42da-8e11-5db8672645c2'
revisit_when: the operator decides the migrating-trackers rule for a tracker with no records
status_since: 2026-12-17
---

**What happened:** 13 of the 47 flat files hold no `PREFIX-N` record: reports, measurements, designs, a worklist. The skill gives one sentence ("a snapshot becomes a report, a policy becomes conventions, by `doc(move)`, on the user's word") and no destination, no naming rule and no link repair. I chose `docs/research/<first-commit-date>-<stem>.md`, and I decided per file whether a living design (`local-semantic-evaluator-design`, `run-command-pipeline`) is a report. A status such as `active` or `draft` carries over unchanged.

**Wanted:** a rule in the skill: how to tell a report from a design from a policy, the destination of each, and the name. Perhaps a living design belongs in a box, not in `docs/research`.

## Now

Waits on the operator: whether the skill gets a rule for a tracker with no records (report, design or policy: destination, name, link repair). Line 21 of the `migrating-trackers` `SKILL.md` is still one sentence. Checked 2026-12-17.
