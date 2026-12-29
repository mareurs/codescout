---
kind: collection
title: 'Codescout usage (agent misuse, not tool defects)'
commit: new-entries
entry_kinds:
- friction
- hookify
fields:
  severity:
    type: enum
    values:
    - low
    - med
    - high
  tool:
    type: scalar
  related:
    type: list
hot_cap: 12
rank:
- "-severity"
initial_status: open
key_style: dated
lifetime: ledger
stale_after: 30d
statuses:
  open: open
  proposed: open
  drafted: open
  landed: terminal
  promoted: terminal
  active: terminal
  deferred: terminal
  dropped: terminal
template: pika-box
template_version: 1
---

# Codescout usage

What the Pika saw an agent do wrong with the codescout tools ("Should have called"), and the substrate rules that follow from it. Not a defect, regression or friction of a codescout tool itself: file those in `quality/frictions` or `quality/bugs`. A `friction` here is one agent misuse; a `hookify` entry is one rule proposed from two or more frictions of the same pattern.

## Frictions

File one with `codescout box <box>/<collection> add --kind friction --title "<one line>" --text body -`, and give the body below on stdin. Put `severity` and `tool` in the `fields` object of the JSON argument, for example `'{"fields":{"severity":"low","tool":"Read"}}'`.

- `open`: observed, the whistle has not landed.
- `landed`: the agent acknowledged the whistle, or stopped repeating in the same turn.
- `promoted`: the pattern became a `hookify` entry. `hookify` sets this status.
- `dropped`: noise. The entry says why in one line.

## Hookify candidates

Run `codescout box <box>/<collection> hookify <friction-key> <friction-key>… --title T --predicate P --decision deny|warn --reason R`. The verb files the `hookify` entry as `proposed`, cites the frictions in `related`, and closes each friction as `promoted`. It refuses fewer than two frictions, because one slip is not a pattern.

- `proposed`: a rule is written down, nobody has drafted it.
- `drafted`: `/hookify` produced the rule file. The entry names the path.
- `active`: the rule runs. Its description cites this entry key.
- `deferred`: not now. The entry says what would change that.

## Check

`codescout box <box>/<collection> check` reports a `hookify` entry with fewer than two cited frictions, and an `active` or `drafted` entry with no `**Rule file:**` line. It skips an entry that is `landed`, `deferred` or `dropped`: a rule moved in from an old tracker has no cited frictions.

## Entry template

Friction:

**When:** <session task and turn>

**Iron Law:** <the rule that the call broke>

**Tool called:** <what the agent invoked>

**Should have called:** <the exact codescout replacement>

**Whistle delivered:** yes | no

Hookify:

**Pattern:** <the misuse predicate in one sentence>

**Predicate:** <tool name and condition>

**Decision:** deny | warn

**Reason text:** <the text that the harness shows>

**Promote when:** <the criterion to graduate to a rule file>
