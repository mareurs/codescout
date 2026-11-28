---
kind: collection
title: System retrospective improvements
lifetime: ledger
commit: new-entries
entry_kinds:
- task
hot_cap: 12
initial_status: open
key_style: dated
stale_after: 30d
statuses:
  open: open
  in-progress: open
  done: terminal
  dropped: terminal
template: issues
template_version: 1
---

# System retrospective improvements

The improvement tasks that the birds-eye retrospective of 2026-09-01 produced, and the tasks that later measurements added to them. One entry per task, titled `SRI-N: <task>`. The reasoning behind the retrospective, its report summary and the dated history of the first tasks are in `docs/research/2026-11-26-system-retrospective-improvements-notes.md`.

## When to open a task

- A structural improvement that a measurement or a retrospective found, too large for a bug entry and with a named done-condition.
- Not here: a defect (the bugs box), a friction with a tool (the frictions box), a decision (the adr box).

## Statuses

- `open`: defined, not started.
- `in-progress`: worked in part. The entry says what is done and what remains.
- `done`: shipped. The entry cites the commit (SHA and patch-id).
- `dropped`: abandoned.

Move an entry with `codescout box system-retrospective-improvements close <entry> done|dropped --text reason -`.

## How to add

Run `codescout box system-retrospective-improvements add --title "SRI-<n>: <task>" --kind task --text body -`, with `<n>` one more than the highest `SRI-N` in the box, and give the entry template on stdin. `add` refuses an empty body.

## Entry template

**Why:** the finding that this task answers, with its evidence.

**Done when:** the check that shows the task is finished.

**Status:** the state and the date of its last change.

## When to open a bug

## How an entry ends
