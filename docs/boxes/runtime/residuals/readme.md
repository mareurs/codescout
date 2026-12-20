---
kind: collection
title: Residuals
lifetime: stream
commit: batched
entry_kinds:
- residual
- measurement
- finding
- script
- decision
default_kind: residual
exit_when: the open residuals of the script runner and the box are done or dropped, the usage measurement for project 2 is recorded, and the evaluation of the ledger refactoring is decided
fields:
  direction:
    type: enum
    values:
    - collections
    - box
    - code-mode
    - memory-and-surface
  source:
    type: scalar
  claimed_by:
    type: scalar
hot_cap: 12
initial_status: open
key_style: dated
owner: codescout maintainer
stale_after: 30d
statuses:
  open: open
  blocked: blocked
  done: terminal
  wontfix: terminal
  superseded: terminal
  promoted: terminal
  dropped: terminal
---

# Residuals

The working record of the ledger refactoring: what is open after each step, what we measured, what we found, the scripts that measured, and the calls made. It is the data of the refactoring's evaluation: no step ends with a list that lives only in a chat.

## Directions

Every entry names its `direction` and its `source`; both go inside `fields` of the `add` JSON. The directions: `collections` (lifecycle collections, the hot view, the tracker migration), `box` (boxes and the harness), `code-mode` (`codescout py`, `codescout call doc`), `memory-and-surface` (the memory system for ledgers, and project 2: taking `doc` actions out of the MCP surface).

## What goes in an entry

One entry per fact.

- **residual**: something left open by a finished step. Say what is open, where it came from and what would close it.
- **measurement**: a number. Give the method, the command, the window, the instrument and what it cannot see (`docs/PROBES.md` lists the instruments we know). A number without its blind spot is not filed.
- **finding**: something learned that changes what we do. Write it so the next person does not repeat the mistake.
- **script**: a script that helped, with its path and what it does.
- **decision**: a call someone could reverse, with the reason.

## Statuses

`blocked` waits on something the entry names: `revisit_when` names the event, or `revisit_by` gives a date. `wontfix` closes an entry that nobody will act on. `dropped` withdraws a decision that no successor replaces.

## Before you send a residual to an agent in a worktree

A worktree's edits reach others only at the merge. Before you dispatch an agent into one:

1. In main: `codescout box runtime/residuals edit <entry> '{"fields":{"claimed_by":"<session id>"}}'`.
2. Run `codescout box flush` and commit that file at once. This box is batched, so nothing is committed before the flush.
3. Then create the worktree. Brief: "Already claimed; close it with the fix."

## Verbs

- `measure-usage`: files the `doc` and `codescout` call counts of `usage.db` as a measurement. `--dry-run` files nothing.

## Rules

- Write in English.
- An entry is an interpretation, not a law: the tree may have moved since it was written. Before you act on an entry, verify each of its claims at the bytes (the code, the tool output, the number). If a claim does not hold, say so in the entry and do not force the fix.
- This collection ends when its `exit_when` holds.
