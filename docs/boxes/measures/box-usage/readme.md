---
kind: collection
title: Measures of box use by agents
commit: new-entries
entry_kinds:
- probe
- measurement
fields:
  topics:
    type: list
  source:
    type: scalar
hot_cap: 12
initial_status: live
key_style: dated
lifetime: ledger
statuses:
  live: open
  retired: terminal
  superseded: terminal
template: probes
template_version: 1
---

# Measures of box use by agents

How agents see and use `codescout box`, counted from the Claude Code transcripts of this repository.

The `measures` box is for measures that score answers against expected answers fixed before the run. This one counts behaviour and has no expected answers; it is here on the operator's word (2026-12-16), so that runs stay comparable over time.

## Entries

- `probe`: what is counted, what is not checked, and the attached script.
- `measurement`: one run of the probe. It names the probe, the window, the build and the numbers.

## Rules

- Commit counts only: no prompt text, no session id, no path of a home folder.
- Give the window and the number of sessions with every share.
- Compare only runs of the same probe version. A changed count is a new probe that supersedes the old one.
- Exclude the session that runs the measure.
