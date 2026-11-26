---
kind: collection
title: Provenance subsystem
lifetime: ledger
commit: new-entries
entry_kinds:
- finding
- gap
- decision
- hazard
- task
hot_cap: 12
initial_status: open
key_style: dated
stale_after: 30d
statuses:
  open: open
  carried: open
  blocked: open
  settled: terminal
  descoped: terminal
  killed: terminal
  superseded: terminal
template: issues
template_version: 1
---

# Provenance subsystem

The state of the provenance and attribution programme: measurement verdicts against pre-registered kill conditions, standing design decisions, hazards not to rediscover, open decisions and buildable work. One entry per item, titled `PV-N: <title>`. The design log of the programme (its reframe, the definition that matters most, the standing decisions, the measurement rounds 2 to 13, the four transferable rules, the hazards and the related artifacts, as of 2026-08-04) is in `docs/research/2026-11-26-provenance-subsystem-programme.md`.

## Kind

- `finding`: a settled measurement result.
- `gap`: a measurement that has not run yet.
- `decision`: an open question that needs a call.
- `hazard`: a known failure mode. Do not rediscover it.
- `task`: buildable work.

## Statuses

- `open`: the item waits for work or a call.
- `carried`: inherited from the design exploration and not yet acted on.
- `blocked`: the entry names what it waits on, in its `Gated on` line.
- `settled`: the result or the decision stands.
- `descoped`: taken out of the programme. The entry says why.
- `killed`: a pre-registered kill condition fired. The entry cites the measurement.
- `superseded`: another entry replaces it. The entry names that entry.

Close an entry with `codescout box provenance-subsystem close <entry> settled|descoped|killed|superseded --text reason -`.

## How to add

Run `codescout box provenance-subsystem add --title "PV-<n>: <title>" --kind finding|gap|decision|hazard|task --text body -`, with `<n>` one more than the highest `PV-N` in the box, and give the entry template on stdin. `add` refuses an empty body.

An entry cited from other documents needs the heading `## PV-<n> — <title>` in its body, because `link_scan` binds a `PV-N` token to a heading of that shape and to nothing else. Without it, a citation of the entry resolves to nothing. `librarian(action="doctor")` shows the citations that resolve to nothing.

## Entry template

**Priority:** `high`, `medium` or `low`. **Gated on:** what the item waits for, or none.

**Detail:** what the item says, in the words that a reader needs to act on it.

**Evidence:** the measurement, the commit or the document that supports it.
