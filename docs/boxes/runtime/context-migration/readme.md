---
kind: collection
title: Context migration
lifetime: stream
entry_kinds:
- lesson
- friction
- script
- decision
- win
- residual
exit_when: every flat tracker in this repository is migrated or deliberately left flat
hot_cap: 12
initial_status: open
stale_after: 14d
statuses:
  open: open
  blocked: blocked
  done: terminal
  superseded: terminal
  promoted: terminal
  dropped: terminal
---

# Context migration

The working record of the move of flat trackers into lifecycle collections (Plan L-E, `docs/superpowers/specs/2026-11-15-tracker-migration-design.md`). We dogfood it: we use the tools we build on our own trackers, and every surprise goes in here.

This is the one box for the migration of trackers to boxes. Every repository files here, claude-plugins included: its frictions, wins and residuals of the move to ledgers and boxes live in this folder and nowhere else.

## What goes in an entry

- **lesson**: something we learned while migrating a tracker, written so the next run does not repeat the mistake.
- **friction**: something that cost time or went wrong in `inventory`, `apply`, `check` or the skill. State what happened, what was expected, and the command.
- **script**: a script or command line that helped, with the path where it lives and what it does.
- **decision**: a call we made that the next person could reverse, with the reason.
- **win**: a way of working that prevented a worse outcome. Say what would have happened without it. A confirmed win stays `open` until it is promoted or dropped.
- **residual**: work that a finished move leaves undone.

## Statuses

`blocked` names what it waits on and needs a `revisit_by` date. `done` means dealt with. `promoted` means the lesson went to a box that lasts or to a file; the entry names it in a `**Promoted to:**` line. `dropped` means nobody will act on it; the entry says why in one line.

## Rules

- Write in English. One entry per fact.
- A friction that is a bug in codescout also gets a file in `docs/issues/`; link it from the entry.
- This collection ends when every flat tracker in this repository is migrated or deliberately left flat (`exit_when`).
