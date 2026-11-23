---
kind: collection
title: Architecture decisions
commit: new-entries
entry_kinds:
- decision
- proposal
fields:
  confidence:
    type: enum
    values:
    - high
    - medium
    - low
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

## Kinds and statuses

- A `decision` is `accepted`, then `superseded` (another replaces it, through `supersede`) or `dropped` (withdrawn, the body says why).
- A `proposal` is `proposed` (file it with `--status proposed`; it needs `revisit_by`), then `adopted` (name the decision with `**Adopted as:** [[key]]`) or `dropped`.

## Anchors

An `accepted` decision that code implements has anchors. In a file over the line limit, anchor the symbol (`path#symbol`), not the file. Anchor line limit: 500.

A decision not to build, or that no code implements, has `**Unanchored:** <why>`. With neither, it reads as decided and not built.

## Premises and amendments

- A premise that is an entry is a `**Rests on:** [[key]]` line.
- A change that keeps the decision in force is a dated paragraph under `## Amendments`. Add the heading with `edit`, then `reaffirm --anchor`. `reaffirm --text` records a check, not an amendment.
- A change that replaces the decision is a `supersede`.

## Self-healing

`check` and `heal` find and repair drift; their docstrings list what each does.

Entries migrated from `docs/adrs/` on 2026-11-23 carry that date as `created`; their own date is in `**Context:**`, and `decisions --at` before 2026-11-23 lists none of them.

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
