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

A sequencing layer over the open bugs of this repository (the box `bugs`: `codescout box bugs`). The bugs answer what is broken. They do not answer what to pick up next: a flat query on the open status cannot express readiness, blockers, or the fact that two bugs need the same decision made once. That is all this queue adds. One entry per queued bug, titled `BL-N: <task>`.

## What it is not

- It does not own bug status. Every entry points at a bug (its `Bug` line), and the bug is authoritative. If an entry says `open` and the bug says fixed, the bug is right and the entry is stale. Never close a bug from here.
- Never treat the one-line `Next` as the instruction. It points at the `## Resume` of the bug, which carries the real next action and its caveats.
- Scope: codescout only. Other repositories solve their own trackers and bugs. The codescout half of a cross-repo finding (a defect in codescout code that only shows in another repository's files) stays here and is fixed against synthetic fixtures.

## Phase

The `Phase` line encodes readiness, not importance. A phase 3 item may matter far more than a phase 1 item. It cannot be started by an agent alone.

- Phase 1, Ready: the mechanism has been read at the bytes and the edit site is named. An agent can open the bug, go to the cited line and work. A named `path:line` is the difference between a bug someone can pick up and a bug someone must first re-investigate.
- Phase 2, Investigate first: the defect is real but the mechanism is inferred, not measured, or the emission site has not been located. Reproduce first, as the `## Resume` of the bug says.
- Phase 3, Blocked: gated on something an agent should not decide alone. That is a set of mutually exclusive options that need one answer (`wontfix` is a legitimate answer), or an external eval run that governs whether any prompt-surface change ships (`src/prompts/README.md`).
- Phase 4, Ledger hygiene: a bug whose frontmatter disagrees with its location, for example a file under `docs/issues/archive/` that still says `status: open`. Archive through the catalog so the status and the move happen together.

## Sequencing

Take entries that share a root shape together, so that one fix gives one consistent signal. When one entry's decision constrains another entry's design, answer the decision first, even if the other entry is nominally less blocked. When you pick by impact and not by readiness, start with the entries whose bug carries measured evidence (hit counts, sessions).

## Statuses

- `open`: queued and ready, or waiting its turn.
- `blocked`: gated on a decision or an external run. The entry names it.
- `zombie`: not seen again, cause unconfirmed.
- `done`: the bug is fixed.
- `done-archived`: the bug is fixed and archived.
- `dropped`: taken out of the queue.

## How to add

Run `codescout box open-issue-work-queue add --title "BL-<n>: <task>" --kind task --text body -`, with `<n>` one more than the highest `BL-N` in the box, and give the entry template on stdin. `add` refuses an empty body.

## Entry template

**Phase:** 1, 2, 3 or 4. **Bug:** the bug entry that this item sequences.

**Next:** one line that points at the `## Resume` of the bug.

**Status note:** what changed in the last move, or nothing.

## When to open a bug

## How an entry ends
