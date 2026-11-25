---
kind: collection
title: Debug recipes
lifetime: ledger
commit: new-entries
entry_kinds:
- recipe
- pitfall
fields:
  question:
    type: scalar
  run:
    type: scalar
  needs:
    type: scalar
  blind_spot:
    type: scalar
  verified_at:
    type: scalar
  source:
    type: scalar
hot_cap: 12
initial_status: current
key_style: dated
owner: whoever debugs or measures codescout
stale_after: 60d
statuses:
  current: open
  stale: open
  promoted: terminal
  dropped: terminal
---

# Debug recipes

The scripts, queries and procedures that answered a debugging or measurement question once and may answer it again. One entry per recipe. A session that must measure something runs `codescout box debug find "<words>"` before it writes a script.

This box is the tier below `docs/PROBES.md`. A probe there has a `--help`, a docstring that states what each predicate counts, and a table row. A recipe here needs none of that: it needs a question, a command that runs, and the blind spot of its number.

## Kinds

- **recipe**: a command, script or short procedure. The body holds the code in a fenced block, so a reader copies it.
- **pitfall**: a way a measurement looks right and is wrong (a `LIKE` over serialised JSON, a `grep -c` that counts lines, a `$?` after a pipe). The body holds the wrong form, the right form and what showed the difference.

## Fields

Put them inside `fields` of the `add` JSON.

- `question`: the question the entry answers, in one sentence.
- `run`: the command line, or the name of the fenced block that holds it.
- `needs`: what must exist before it runs, and how long it takes (a leased slot, `usage.db`, a btrfs mount, minutes under load).
- `blind_spot`: what its number cannot see. A recipe without it is not ready.
- `verified_at`: the commit or the date on which it last ran, and where.
- `source`: `path:line` of the document it was copied from, when it was.

## Statuses

- `current`: runs as written at `verified_at`.
- `stale`: it failed, or its inputs changed. Say what changed; the entry stays hot until it is repaired or dropped.
- `promoted`: it became a file in `scripts/` with a `--help` and a row in `docs/PROBES.md`. Name both. Promote a recipe the second time someone runs it.
- `dropped`: say why.

## Rules

- Write in English.
- A copied recipe keeps its original in place. The entry names it in `source`. When the original changes, the entry is `stale` until someone compares.
- A recipe that needs a lease runs through `scripts/with-slot.sh`, not through a hand-set `CARGO_TARGET_DIR`.
- Run a recipe once before you file it, or write `verified_at: not run`.
- Not here: a result log (it goes to the tracker of its subject), a bug (`codescout box bugs`), a convention (`docs/conventions/`).
