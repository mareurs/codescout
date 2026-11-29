---
kind: collection
title: Windows platform support
lifetime: ledger
commit: new-entries
entry_kinds:
- bug
fields:
  severity:
    type: enum
    values:
    - low
    - medium
    - high
  claimed_by:
    type: scalar
  unverified:
    type: scalar
  no_fix_commit:
    type: scalar
  last_observed:
    type: scalar
  related:
    type: list
hot_cap: 12
rank:
- "-severity"
initial_status: open
key_style: dated
stale_after: 30d
statuses:
  open: open
  taken: open
  investigating: open
  zombie: open
  fixed: terminal
  mitigated: terminal
  wontfix: terminal
  superseded: terminal
template: issues
template_version: 1
---

# Windows platform support

The bugs of this repository. One entry per bug. An entry ends as `fixed`, `mitigated`, `wontfix` or `superseded`.

## Statuses

- `open`: logged, not started. `taken`: a live session holds it; set `claimed_by` to its session id.
- `investigating`: worked, no live owner. `zombie`: not seen again, cause unconfirmed; set `last_observed`.
- `fixed`: cause removed, regression test, verified. `mitigated`: workaround only.
- `wontfix`: the entry says why. `superseded`: another entry covers it.

## Entry template

**Summary:** what is broken, and who is affected.

**Symptom:** the exact observed behavior, verbatim.

**Reproduction:** copy-pasteable steps, with the output of `git rev-parse HEAD`.

**Root cause:** the mechanism, with `path:line`. Add one line for what measured it.

**Evidence:** quoted output, with its source.

**Fix:** where the change lives. A workaround stays `mitigated`.

**Tests added:** the regression test and its `path:line`, or why there is none.

**Resume:** the next concrete action.
