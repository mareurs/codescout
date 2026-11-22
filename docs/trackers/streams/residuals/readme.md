---
kind: collection
title: Residuals
commit: new-entries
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
---

# Residuals

The working record of the ledger refactoring: what is still open after each step, what we measured, what we found, the scripts that did the measuring, and the calls we made. Four directions run in it and converge, so every entry names the one it belongs to. The record exists so the evaluation of the whole refactoring has data and a place to put it, and so no step ends with a list that lives only in a chat.

## Directions

The `direction` field of an entry is one of:

- `collections`: lifecycle collections, the hot view, the tracker migration.
- `box`: boxes and the harness (`codescout box`, the verbs, the commit of new entries).
- `code-mode`: `codescout py` and the door `codescout call doc`.
- `memory-and-surface`: the memory system for ledgers, and project 2 (taking `doc` actions out of the MCP surface).

## What goes in an entry

One entry per fact. The entry kind says what it is:

- **residual**: something left open by a finished step. Say what is open, where it came from (`source`) and what would close it.
- **measurement**: a number. Give the method, the command that produced it, the window, the instrument and what the instrument cannot see (`docs/PROBES.md` lists the instruments we already know). A number without its instrument's blind spot is not filed.
- **finding**: something we learned that changes what we do. Write it so the next person does not repeat the mistake.
- **script**: a script that helped, with its path and what it does. A script of this box is a verb in `.codescout/scripts/residuals/`.
- **decision**: a call that someone could reverse, with the reason.

## Statuses

- `open`: not dealt with. Open entries show in the session-start hot view.
- `blocked`: waiting on something the entry names. Needs a `revisit_by` date.
- `done`: dealt with. Terminal.
- `wontfix`: decided against. The entry says why. Terminal.

## Verbs

- `add`: a core verb. It files one entry, commits it as `commit: new-entries` says, and refuses a live entry with the same title. The entry is one JSON object with the keys `entry_kind`, `title`, `body`, `status` and `fields` (`direction` and `source` go inside `fields`): `codescout box residuals add < entry.json`.
- `measure-usage`: counts, in this checkout's `usage.db`, the `doc` actions called through MCP and the runs of `codescout py`, `codescout call doc` and `codescout box`, and files the result as a measurement. `--dry-run` prints it and files nothing.

## Rules

- Write in English.
- File with `codescout box residuals add`, so the new entry is committed by the box and nothing else is.
- A bug in codescout also gets a file in `docs/issues/`; link it from the entry.
- This collection ends when its `exit_when` holds.
