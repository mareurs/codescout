---
kind: collection
title: 'Carbon Migration: v2 Architecture, Box v2 & Code-Intel Fixes'
commit: new-entries
entry_kinds:
- note
- decision
- invariant
- lesson
- residual
- bug
exit_when: every entry is terminal
ended: 2026-12-24
hot_cap: 12
initial_status: open
key_style: dated
lifetime: stream
stale_after: 30d
statuses:
  open: open
  done: terminal
  promoted: terminal
  dropped: terminal
template: sprint
template_version: 1
---

# Carbon Migration: v2 Architecture, Box v2 & Code-Intel Fixes

The log of the Carbon Migration stream: decoupling the v1 monolith into an acyclic DAG, fixing verified LSP/cache bottlenecks, evolving `box` into Trait-Typed Relational Packages (Box v2), and validating the lean `--profile code-intel` direction.

**Full baseline report:** `docs/reviews/2026-12-04-architecture-review-and-v2-blueprint.md` (HEAD `19643905b`).

It holds what is true while the plan runs: a choice, a deviation, a rule the change must keep, something the code or a tool taught. It ends when every entry is terminal, and `codescout box runtime/carbon-migration end` ends the collection.

## Entry template

**What happened or what I chose:** <one or two lines>

**Why it matters later:** <the reason to keep it, or "only while the plan runs">
