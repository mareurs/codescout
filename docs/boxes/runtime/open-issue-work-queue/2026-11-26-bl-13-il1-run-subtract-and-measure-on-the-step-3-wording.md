---
kind: entry
status: done-archived
title: 'BL-13: IL1: run subtract-and-measure on the step-3 wording'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-13
**Task:** IL1: run subtract-and-measure on the step-3 wording — ran as hamsa [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]], clause LOST (base 10/10, clause 8/10 vs a ≤ 1/10 ship bar), reverted at `32b34efa` behind an inverted guard
**Status:** done-archived
**Phase:** 3
**Bug:** [[2026-08-15-il1-always-loaded-text-omits-the-overlap-condition]]
**Next:** DONE 2026-08-18. The arms ran as prompt-hamsa [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]] and the clause LOST: arm A (base, no clause) 10/10 planned the refused bare line-range read — deficit confirmed against the >= 3/10 bar — and arm B (clause) 8/10, against a ship bar of <= 1/10. 0/10 -> 2/10 passing is Fisher p~0.47, noise. Reverted at `32b34efa` on `experiments` with an INVERTED guard test (`il1_does_not_carry_the_refuted_overlap_clause`) so the clause cannot return unmeasured. Why it failed is the reusable part: the clause is informational, not directive — it states the gate's condition but supplies no procedure, and an agent asked for lines 40-55 cannot know whether they overlap without checking. The bug closed `fixed` on steps 1-2 (the code: head-read exemption + extent-ordered hint, which exempt 102 of 103 `start == 1` refusals and were never subject to this gate) and is archived at `docs/issues/archive/2026-08-15-il1-always-loaded-text-omits-the-overlap-condition.md`. Successor, if anyone wants it: a DIRECTIVE wording needs its own A-N row and treatment arm — the base arm is already measured at 10/10.

### BL-13 — IL1: run subtract-and-measure on the step-3 wording
**done** — ran as prompt-hamsa [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]] and the clause LOST; reverted behind an inverted guard.
