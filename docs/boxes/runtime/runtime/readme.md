---
kind: collection
title: Runtime
lifetime: ledger
candidate_min: 5
commit: new-entries
entry_kinds:
- note
- question
- idea
- lesson
- residual
- script
- decision
- measurement
default_kind: note
fields:
  topics:
    type: list
  source:
    type: scalar
  not_a_box:
    type: scalar
hot_cap: 12
initial_status: open
key_style: dated
stale_after: 30d
statuses:
  open: open
  blocked: blocked
  done: terminal
  promoted: terminal
  dropped: terminal
  superseded: terminal
template: runtime
---

# Runtime

The entries of this repository that no other box holds: notes, questions, ideas, lessons, scripts, decisions and measurements. It never ends.

## Entry template

**What:** <one line>

**Why it matters:** <one line>

**Next step:** <one line, or "none">
