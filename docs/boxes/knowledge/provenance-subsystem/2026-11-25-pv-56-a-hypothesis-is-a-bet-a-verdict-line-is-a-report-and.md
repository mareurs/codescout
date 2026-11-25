---
kind: entry
status: settled
title: 'PV-56: A hypothesis is a bet, a verdict line is a report, and only one of them is self-settling'
closed: 2026-11-25
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-56
**Type:** hazard
**Status:** settled
**Priority:** med
**Title:** A hypothesis is a bet; a verdict line is a report — and only one of them is self-settling
**Detail:** Two automated verdict lines in this programme printed the opposite of the numbers directly above them (round 9's ratio test on a ~2% base, round 11's `spread < range`). Both times the underlying numbers were correct. The distinction that matters: a HYPOTHESIS is a bet placed before the draw — being wrong at 2-in-3 is fine when bets are cheap and each is settled, which is the process working. A VERDICT LINE is a report of a draw that already happened, so there is nothing left to settle it against; the reader takes it as the result and moves on. FIX: make verdict lines state their own test inline — `ONE LAW (spread 45.9% < range 51.7%)` — which converts a report back into a checkable claim and re-exposes the bet the summary had silently resolved.
**Evidence:** round9.json; round11.json
**Gated on:** -

#### PV-56 — A hypothesis is a bet, a verdict line is a report, and only one of them is self-settling
`hazard` · **settled**
