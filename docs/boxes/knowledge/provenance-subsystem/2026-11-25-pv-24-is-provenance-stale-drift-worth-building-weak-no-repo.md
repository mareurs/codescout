---
kind: entry
status: open
title: 'PV-24: Is provenance-stale drift worth building? — weak NO, repo-dependent'
created: 2026-11-25
entry_kind: decision
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-24]]
**Type:** decision
**Status:** open
**Priority:** low
**Title:** Is provenance-stale drift worth building? — weak NO, repo-dependent
**Detail:** [[2026-11-25-pv-9-done-m6-measured-spec-churn-is-same-session-not-long:PV-9]] unblocks this. Only 5.7% of derivations see a spec change at >30 days and 2.1% at >90 days; the 58.4% headline is same-session iteration (median lag 0.67d) that ordinary review already catches. Weak no in general. The single outlier repo (31.2% at >30d) now has a STRUCTURAL explanation rather than being an anomaly: 41% of its long-lag events (29 of 71) come from one agent-owned design-system documentation tree, with the rest concentrated in ADR subtrees (architecture, design-system, calendar, features, practices). Median revisions-per-spec is 1 there and 1 in the comparison repo, so specs do not churn more — a SUBSET of specs gets revisited months later. PREDICATE FOR WHO THIS FEATURE SUITS: repos carrying a durable design-system / ADR corpus that outlives the sessions referencing it. NOT repos whose docs are session-scoped plans and trackers revised in the same sitting. GOVERNANCE (added on review): the predicate was derived retrospectively over 11,608 commits, so if ever offered as opt-in it must be gated on a repo running that same retrospective ON ITSELF, not on a maintainer's judgement. The gap between 'we have ADRs' and 'our ADRs get revised months after code derives from them' is precisely where self-assessment fails.
**Evidence:** [[2026-11-25-pv-9-done-m6-measured-spec-churn-is-same-session-not-long:PV-9]]; round2_git.json; M6 outlier analysis
**Gated on:** -
