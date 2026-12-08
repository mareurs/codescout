---
name: decision
version: 1
verbs:
  accept: accepted
  adopt: adopted
  drop: dropped
entry_kinds:
- decision
statuses:
  proposed: deferred
  accepted: open
  adopted: terminal
  superseded: terminal
  dropped: terminal
initial_status: accepted
fields:
  confidence: {type: enum, values: [high, med, low]}
  source: {type: scalar}
anchored_kinds:
- decision
judged_kinds:
- decision
---
