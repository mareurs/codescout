---
kind: collection
title: Tracker hygiene sweeps
commit: new-entries
entry_kinds:
- sweep
exit_when: the repository stops running tracker hygiene
fields:
  next_sweep_due:
    type: scalar
hot_cap: 12
initial_status: open
key_style: dated
lifetime: stream
stale_after: 30d
statuses:
  open: open
  done: terminal
  promoted: terminal
  dropped: terminal
template: hygiene-box
template_version: 1
---

# Tracker hygiene sweeps

The log of the `codescout-companion:tracker-hygiene` skill. The skill adds the entries; the SessionStart hook reads the due date.

## What goes here

- `sweep`: one per sweep, filed with `--status done`. The body holds the scope, the table of findings per detector, every reject with its verbatim reason, the fixes applied, and the detector trust table after the update. The frontmatter field `next_sweep_due` (`YYYY-MM-DD`) is the sweep date plus 30 days. The newest `sweep` entry is the state of the project: the next sweep reads its trust table, and the hook reads the greatest `next_sweep_due`.

A note about the skill itself does not go here: it is a friction of the repository that develops the skill (`SKILL.md`, Phase 5). The `HY-N` entries are such notes from before; they stay for their citations.

## How an entry ends

- `done`: the sweep ran. A `sweep` starts here.
- `promoted`: the entry moved to another box; it names the target.
- `dropped`: the sweep was filed by mistake. The entry says why in one line.

## Entry template

The skill holds it: `skills/tracker-hygiene/references/tracker-hygiene-log-template.md`.
