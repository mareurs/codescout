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

The working record of the ledger refactoring: what is open after each step, what we measured, what we found, the scripts that measured, and the calls made. It gives the evaluation of the whole refactoring its data, so no step ends with a list that lives only in a chat.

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

`blocked` waits on something the entry names and needs a `revisit_by` date. `wontfix` says why. `dropped` withdraws a decision that no successor replaces; the body says why.

## Verbs

- `measure-usage`: counts, in this checkout's `usage.db`, the `doc` actions called through MCP and the runs of `codescout py`, `codescout call doc` and `codescout box`, and files the result as a measurement. `--dry-run` prints it and files nothing.

## Rules

- Write in English. A bug in codescout also gets a file in `docs/issues/`; link it from the entry.
- An entry is an interpretation, not a law. It records what someone saw at one time, and the tree may have moved since. Before you act on an entry, verify each of its claims at the bytes (the code, the tool output, the number). If a claim does not hold, say so in the entry and do not force the fix.
- This collection ends when its `exit_when` holds.
