---
kind: entry
status: done
title: D10's inaugural run caught exactly the survey-predicted stale logs; surfaced two promotion-nuance cases
closed: 2026-12-25
created: 2026-07-17
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-1 — D10's inaugural run caught exactly the survey-predicted stale logs; surfaced two promotion-nuance cases

**Verdict:** hit

**Sweep:** 2026-07-17 (this ledger).

**Observation:** D10 fired on 4 session logs and correctly excluded the fresh work streams (worktree-overlay, tracker-redesign) and the working-tree-modified `pi-integration` (27d by commit but actively edited) and the 20-day `structural-edit-gate` (under threshold). Two apply-time nuances that the bare detector doesn't capture but the distill procedure surfaced: (1) a win whose promote-when is MET can still be non-promotable if a later correction/ADR **superseded** it (dzo W-4); (2) a fired win can be legitimately **declined** to protect a curated durable surface from low-impact bloat (vdi W-5).

**Proposal:** D10 step-1 ("promote wins") should explicitly say: check for a superseding correction/ADR before promoting a fired win, and weigh curated-surface bloat (defer low-impact rules to the archived body, don't force them into a capped memory). Promote-when firing is necessary, not sufficient.

**Promote-when:** same shape (superseded-fired-win, or curated-surface-decline) recurs in a second sweep → PR the step-1 refinement into `tracker-hygiene/SKILL.md`.

**Resolution 2026-07-17 (codescout [[2026-11-25-a-18-the-tracker-hygiene-supersession-guard-is-not-warranted:A-18]], prompt-tdd):** the step-1 refinement is **NO-SHIP**. Base-arm eval (skill @1.15.0, no guard, sonnet, n=10×2): superseded-win scenario 10/10 WITHHOLD, non-superseded mutation twin 10/10 PROMOTE = 20/20 correct discrimination. Sonnet already cross-checks a superseding correction before promoting, so adding a supersession guard to step-1 would be a dead rule (H2 accretion). [[codescout-hygiene:HY-1]] stays a **hit** (D10 fired correctly); the *refinement proposal* is retired as unwarranted. Residue: sonnet-only (Fable/Haiku untested); the curated-surface-bloat half (vdi W-5) is taste, never evalled. Regression guards kept: `prompt-engineering/scenarios/skills/tracker-hygiene-d10-{superseded,clean-twin}`.

## Closed

the proposed guard was measured (20 of 20 right without it) and refused; the entry itself records NO-SHIP
