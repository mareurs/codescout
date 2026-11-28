---
kind: collection
title: Open-issue work queue
lifetime: ledger
commit: new-entries
entry_kinds:
- task
hot_cap: 12
initial_status: open
key_style: dated
stale_after: 30d
statuses:
  open: open
  blocked: open
  zombie: open
  done: terminal
  done-archived: terminal
  dropped: terminal
template: issues
template_version: 1
---

# Open-issue work queue

A sequencing layer over the open bugs of this repository (the box `bugs`: `codescout box bugs`). The bugs say what is broken. They do not say what to pick up next: a flat query on the open status cannot show readiness, blockers, or two bugs that need one decision. This queue adds that and nothing more. One entry per queued bug, titled `BL-N: <task>`.

## What it is not

- It does not own bug status. The `Bug` line of an entry points at the authoritative bug: if the entry says `open` and the bug says fixed, the entry is stale. Never close a bug from here.
- The one-line `Next` is a pointer, not the instruction: the `## Resume` of the bug carries the real next action and its caveats.
- Scope: codescout only. The codescout half of a cross-repo finding (a codescout defect that only shows in another repository's files) stays here and is fixed against synthetic fixtures.

## Phase

The `Phase` line encodes readiness, not importance: a phase 3 item may matter far more than a phase 1 item, but an agent cannot start it alone.

- Phase 1, Ready: the mechanism was read at the bytes and the edit site is named (`path:line`). An agent can open the bug, go to that line and work.
- Phase 2, Investigate first: the defect is real but the mechanism is inferred, not measured, or the emission site has not been located. Reproduce first, as the `## Resume` of the bug says.
- Phase 3, Blocked: gated on something an agent should not decide alone: mutually exclusive options that need one answer (`wontfix` is a legitimate answer), or an external eval run that governs whether a prompt-surface change ships (`src/prompts/README.md`).
- Phase 4, Ledger hygiene: a bug whose frontmatter disagrees with its location, for example a file under `docs/issues/archive/` that still says `status: open`. Archive through the catalog so the status and the move happen together.

## Sequencing

Take entries that share a root shape together, so that one fix gives one signal. When one entry's decision constrains another's design, answer the decision first. When you pick by impact, start with the entries whose bug carries measured evidence (hit counts, sessions).

## Statuses

- `open`: queued, ready or waiting. `blocked`: gated on a decision or an external run; the entry names it.
- `zombie`: not seen again, cause unconfirmed. `dropped`: taken out of the queue.
- `done`: the bug is fixed. `done-archived`: fixed and archived.

## How to add

Run `codescout box open-issue-work-queue add --title "BL-<n>: <task>" --kind task --text body -`, with `<n>` one more than the highest `BL-N` in the box, and give the entry template on stdin. `add` refuses an empty body.

## Entry template

**Phase:** 1, 2, 3 or 4. **Bug:** the bug entry that this item sequences.

**Next:** one line that points at the `## Resume` of the bug.

**Status note:** what changed in the last move, or nothing.

## When to open a bug

## How an entry ends
