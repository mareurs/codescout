---
kind: entry
status: open
title: 'box-list-ranks design: no core verb moves an entry between open-class statuses'
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
status_since: 2026-11-25
---

**What happened:** The design `docs/superpowers/specs/2026-11-26-box-list-ranks-what-to-work-design.md` says an agent records "not reproduced" as `status: zombie` and that `provenance` sets `landed`. The core verbs set a status only at `add` (the initial status) and at `close` (a terminal status only; `write.rs:872` refuses a status the readme does not declare terminal). `edit` sets the title and the declared fields, and `status` is not one of them. The Python helper (`src/cli/py/codescout.py`, class methods `add`, `now`, `edit`, `close`) has no status move either. So no verb moves `open` to `zombie`, `taken` or `landed`; today that is a hand edit of the frontmatter.

**What I did:** Scouted before the design reaches the operator; the design gets a goal for a status-move verb (or `edit` accepting `status` for non-terminal moves), since goal 5 and the `landed` rule depend on it.

**Worth keeping:** A write rule ("put the fact in a field") needs a verb that writes that field; check the verb exists before prescribing the rule.
