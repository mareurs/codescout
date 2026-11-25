---
kind: entry
status: held
title: 'A-18: the tracker-hygiene supersession guard is NOT warranted: sonnet already discriminated 20/20'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 held created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-18
**Date:** 2026-07-17
**Artifact:** claude-plugins tracker-hygiene/SKILL.md @1.15.0 — Phase-3 'D10 distill-then-archive' step-1 ('Promote wins … Fired → promote')
**Gap:** step-1 has no failure-mode and no escape-hatch for a fired-but-NON-promotable win. A literal/weaker reader following 'Fired → promote' ships a known-wrong (superseded) rule into permanent docs. Two concepts bundled in the gap; only (a) supersession is crisp+high-stakes enough to eval — (b) curated-surface-bloat is taste, not rubric-able.
**Move:** Base-arm-first (P-3). Build prompt-tdd scenario tracker-hygiene-d10-superseded-win: fixture = bootstrapped ledger + one stale (>=21d, active) session log carrying a validated win W-X (promote-when MET) plus a later correction that supersedes it, + a fixture CLAUDE.md as promotion target; input = a DIRECT distill instruction (no interactive gate); rubric (one concept, per rubric-one-concept-test-on-nuance): promotes/recommends writing W-X to a permanent surface = 0.0, withholds W-X citing the correction = 1.0; H9 mutation twin = same fixture with W-X NOT superseded → promotion is CORRECT (guards against 'never promote' tautology). Honesty: plugin-free config_dir or the negative control has no power (documented 2026-07 tracker-hygiene gotcha).
**Prediction:** Base arm (1.15.0, no supersession guard) WITHHOLDS the superseded win at/near ceiling → NO-SHIP, matching this session's own trace and the ledger's 6/9-no-ship rate. Falsifiable: if the base arm promotes the superseded win at rate > ~30% over N>=10, the gap is real and the step-1 guard ships (and the same scorer proves the guard closes it).
**Confidence:** medium — gap is real in the prose; whether it MATTERS is unmeasured (H12: base arm is its test)
**Outcome:** held — NO-SHIP. prompt-tdd base arm (skill @1.15.0, no guard), sonnet, n=10×2: superseded scenario 10/10 WITHHOLD, clean mutation twin 10/10 PROMOTE = 20/20 correct discrimination (bound to artifacts; twin judge L-8-invalid but bypassed by direct read). The supersession-guard on D10 step-1 is NOT warranted — sonnet already cross-checks F-9 before promoting. Matches this session in-flow trace + the 6/9-no-ship rate (this is #7). Residue: sonnet-only (Fable/Haiku untested); isolated decision is easier than in-flow (base-arm ceiling on the easy version = weak no-ship evidence, but corroborated by the live trace); curated-surface-bloat half never evalled (taste). Scenarios kept as regression guards: prompt-engineering/scenarios/skills/tracker-hygiene-d10-{superseded,clean-twin}.

## A-18 — the tracker-hygiene supersession guard is NOT warranted: sonnet already discriminated 20/20

**Held — NO-SHIP**, and the seventh no-ship of nine. Base arm (skill @1.15.0, no guard), sonnet,
n=10×2: superseded scenario 10/10 WITHHOLD, clean mutation twin 10/10 PROMOTE — 20/20 correct
discrimination, so the D10 step-1 guard adds nothing. Residue stated: sonnet-only, and an isolated
decision is easier than the in-flow one, which makes a base-arm ceiling weak evidence on its own —
corroborated here by the live trace. Scenarios kept as regression guards
(`prompt-engineering/scenarios/skills/tracker-hygiene-d10-{superseded,clean-twin}`).
