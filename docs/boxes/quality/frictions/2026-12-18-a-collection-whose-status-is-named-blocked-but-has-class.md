---
kind: entry
status: fixed-verified
title: A collection whose status is named blocked but has class open refuses revisit_when, and the refusal says no status is blocked
closed: 2026-12-20
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:9d56d5a3-7ff3-49d2-aed8-b677b149a1e1'
- '2026-12-20 inbox -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: 9d56d5a3-7ff3-49d2-aed8-b677b149a1e1
severity: low
status_since: 2026-12-20
tool: codescout box edit
---

Reproduction: in a collection made from the `issues` template (statuses `blocked: open`), `codescout box <c> edit <e> '{"status":"blocked","fields":{"revisit_when":"<event>"}}'` gives: status "blocked" takes no revisit_by date or revisit_when event, remove it, because no status of this collection is blocked or deferred. The status is literally named `blocked`, so the message reads as a contradiction. An agent that defers an entry for the operator cannot store the trigger in a field and puts it in the body (two more calls: frontmatter and body edits must be separate). `block <e>` is also absent there ("has no verb block"), while the residuals bug's doc teaches `block <entry> '{...}'`. Fix options: the issues template maps `blocked` to the blocked class, or the refusal names the class ("status blocked has class open here").


## Evidence (auto)

- row 650791 · call:box runtime/open-issue-work-queue/edit · - · 2026-12-18 15:42:21.689 · exit code 2: `old` and `new` change the body, `title`, `fields` and `status` change the frontmatter; give one kind of change per call
- row 650790 · call:box runtime/open-issue-work-queue/edit · - · 2026-12-18 15:42:17.588 · exit code 2: the entry cannot be updated: status "blocked" takes no revisit_by date or revisit_when event, remove it, because no status of this collection is blocked or deferred, the classes that take
- row 650788 · call:box runtime/open-issue-work-queue/block · - · 2026-12-18 15:42:12.254 · exit code 2: box runtime/open-issue-work-queue has no verb "block"; its verbs: none; core verbs: add, check, close, decisions, edit, end, find, help, list, now, promote, reaffirm, show, supersede, tim

## Now

Fixed in 56acc0d49: the refusal now names the class the status has ("this collection gives it the class open") and the readme fix. The issues template still maps blocked to open; that mapping is unchanged. fixed-verified waits on scripts/friction-probe.py.

## Closed

Verified fixed at HEAD c1592d562, 2026-12-20, by a read-only check of the code. For blocked: open the refusal now says the collection gives it the class open, that only blocked and deferred take a revisit, and what to change in the readme (src/librarian/lifecycle/write.rs:90-118, all four call sites); test a_refused_revisit_on_a_status_named_like_another_class_names_its_class, src/librarian/lifecycle/write/tests.rs:480, in 56acc0d49. Residual: the issues template still maps blocked to open, so revisit_when is still refused there; no block verb.
