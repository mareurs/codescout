---
kind: collection
title: Architecture decisions
lifetime: ledger
commit: new-entries
entry_kinds:
- decision
- proposal
default_kind: decision
fields:
  confidence:
    type: enum
    values:
    - high
    - med
    - low
    required: true
  source:
    type: scalar
hot_cap: 12
initial_status: accepted
key_style: dated
statuses:
  proposed: deferred
  accepted: open
  adopted: terminal
  superseded: terminal
  dropped: terminal
template: adr
---

# Architecture decisions

Decisions about the system, with their alternatives and what they cost. Not here: a working law (it goes to conventions), a bug, an idea not decided.

## Entry template

**Decision:** one sentence.

**Scope:** what it covers, and what it does not.

**Context:** the constraints and drivers, dated.

**Alternatives considered:** each, with why it lost.

**Consequences:** now easier; now harder.

**Change scenarios absorbed:** the named future changes it protects against.

**Revisit-when:** the trigger.

**Evidence:** the path:line or symbol that implements it.

A proposal adds, after Decision: **Experiments:** each experiment that decides it. **Decides when:** the pass rule, fixed before the run.
