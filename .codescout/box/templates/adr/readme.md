---
box: knowledge
collection: adr
lifetime: ledger
singleton: false
summary: decisions about the system, each with its alternatives, its cost and its anchors
version: 1
entry_kinds:
- decision
- proposal
statuses:
  proposed: deferred
  accepted: open
  adopted: terminal
  superseded: terminal
  dropped: terminal
initial_status: accepted
fields:
  confidence: {type: enum, values: [high, med, low], required: true}
  source: {type: scalar}
commit: new-entries
key_style: dated
hot_cap: 12
---

# {title}

Decisions about the system, with their alternatives and what they cost. Not here: a working law (it goes to conventions), a bug, an idea not decided.

## Kinds and statuses

- A `decision` is `accepted`, then `superseded` (another replaces it, through `supersede`) or `dropped` (withdrawn, the body says why).
- A `proposal` is `proposed`, then `adopted` (name the decision with `**Adopted as:** [[key]]`) or `dropped`. File it with `add --kind proposal --status proposed` and a `revisit_when` event or a `revisit_by` date in the JSON: `{"fields": {"revisit_when": "<what decides it>"}}`.

## Anchors

An `accepted` decision that code implements has anchors. In a file over the line limit, anchor the symbol (`path#symbol`), not the file. Anchor line limit: 500.

A decision not to build, or that no code implements, has `**Unanchored:** <why>`. With neither, it reads as decided and not built.

## Premises and amendments

- A premise that is an entry is a `**Rests on:** [[key]]` line.
- Use `edit` to record a change that keeps the decision in force as a dated paragraph under `## Amendments`, with the reason. Commit changed anchor files, then run `reaffirm <entry>`. To replace targets, pass each target to keep with `--anchor <target>`. `reaffirm --text reason -` records a check.
- A change that replaces the decision is a `supersede`.

## Self-healing

`check` and `heal` find and repair drift; their docstrings list what each does.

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
