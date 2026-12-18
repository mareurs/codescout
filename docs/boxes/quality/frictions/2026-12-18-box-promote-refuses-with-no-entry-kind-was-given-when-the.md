---
kind: entry
status: duplicate
title: box promote refuses with 'no entry kind was given' when the entry's own kind is declared by the target
closed: 2026-12-18
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:9d56d5a3-7ff3-49d2-aed8-b677b149a1e1'
- '2026-12-18 inbox -> duplicate codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: 9d56d5a3-7ff3-49d2-aed8-b677b149a1e1
severity: low
status_since: 2026-12-18
tool: codescout box promote
---

Reproduction: a root-ledger entry with `entry_kind: note`; the target readme declares `lesson, pattern, idea, note`. `codescout box promote <entry> --to <box>/<collection>` gives "NOT DONE — no entry kind was given, and box `<box>/<collection>` declares 4 entry kinds: lesson, pattern, idea, note". The entry carries a kind and the target takes it, so the intent is clear; the move costs a second call with `--kind note`, and a move of many entries of mixed kinds needs a script that reads each entry's frontmatter. Expected: keep the entry's kind when the target declares it, and ask for `--kind` only when it does not. Same refusal text as the `box add` signature measured in 2026-12-16-box-add-the-root-ledger-needs-kind-but-the-project-rule-says.


## Evidence (auto)

- row 650791 · call:box runtime/open-issue-work-queue/edit · - · 2026-12-18 15:42:21.689 · exit code 2: `old` and `new` change the body, `title`, `fields` and `status` change the frontmatter; give one kind of change per call
- row 650790 · call:box runtime/open-issue-work-queue/edit · - · 2026-12-18 15:42:17.588 · exit code 2: the entry cannot be updated: status "blocked" takes no revisit_by date or revisit_when event, remove it, because no status of this collection is blocked or deferred, the classes that take
- row 650788 · call:box runtime/open-issue-work-queue/block · - · 2026-12-18 15:42:12.254 · exit code 2: box runtime/open-issue-work-queue has no verb "block"; its verbs: none; core verbs: add, check, close, decisions, edit, end, find, help, list, now, promote, reaffirm, show, supersede, tim

## Closed

One case of FR-19 (2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals): box verbs do not share one vocabulary. The case is listed there and its count is in the FR-19 query; a fix and its re-measure go through FR-19.
