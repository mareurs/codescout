---
name: bug
version: 1
verbs:
  take: taken
  fix: fixed
  mitigate: mitigated
  wontfix: wontfix
entry_kinds:
- bug
- friction
statuses:
  open: open
  taken: open
  investigating: open
  zombie: open
  landed: open
  fixed: terminal
  mitigated: terminal
  wontfix: terminal
  superseded: terminal
initial_status: open
fields:
  severity: {type: enum, values: [high, med, low], required: true}
  claimed_by: {type: scalar}
  unverified: {type: scalar}
  no_fix_commit: {type: scalar}
  last_observed: {type: scalar}
  related: {type: list}
hints: {landed: verify, zombie: reproduce first}
anchored_kinds:
- bug
- friction
shared_anchor_kinds:
- bug
- friction
---
