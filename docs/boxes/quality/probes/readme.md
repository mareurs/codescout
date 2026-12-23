---
kind: collection
title: Probes of the quality box
commit: new-entries
entry_kinds:
- probe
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

# Probes of the quality box

A probe is a script that measures; it is not a box verb. One entry holds one probe: what it measures, what it does not check, and the attached script.

## What counts as a probe

A probe reports on the system's state or history and is meant to be re-run and compared over time. It measures something and prints a result, or scores a corpus. A script that builds, installs, fetches or captures is infrastructure, not an instrument: it stays in `scripts/` and has no entry. Before you quote a number from a probe, read the laws that `docs/PROBES.md` lists under *Before you trust any probe*.

## How an entry ends

- `retired`: nobody runs it and nothing cites it. The body says why.
- `superseded`: another probe answers the same question. The body names it.

## Rules

- Attach the script with `add --attach <file>`; do not copy it to another folder. A script that CI, a hook or another script runs or loads by path stays where it is: the **Run** line of its entry names that path and says why. The test of a script is not such a caller: it moves with the script.
- A script that needs a package the Python environment does not have says so in its first lines.
- A probe reads; a script that writes states it in **Measures** and takes `--apply` or `--dry-run`.
- `codescout py` runs the script in your working directory.
- Give every entry at least one topic. Reuse a topic that `codescout box list` shows.
- Tag every entry `probe`: `add` takes `{"tags":["probe"]}`. `codescout box find "Measures" --tag probe` lists the probes of every box (`--all` adds the retired ones).
