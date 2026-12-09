---
kind: entry
status: done
title: An Opus plan review before dispatch caught three false claims in the plan and spec
closed: 2026-11-12
created: 2026-11-12
entry_kind: win
status_since: 2026-11-12
archived: 2026-12-01
---

## W-4 — An Opus plan review before dispatch caught three false claims in the plan and spec

**Valid:** dated 2026-11-12

**Observed:** Before dispatching the five-task lifecycle-cleanup plan, an Opus reviewer read the spec, the plan and the code it touches, and checked each claim of the plan against the code. It reported 1 critical, 5 important and 7 minor findings. I verified the critical one and two of the important ones by running the code or the command ([[knowledge-log-tracker-organization-session-log:F-2]] lists them). The plan was rewritten before any implementer started.

**Counterfactual:** the first implementer would have met a plan test that a correct implementation fails (`LedgerQuiet` is also emitted), and would have had to retry or bend the test. The spec's false "as it does today" would have shipped a changed behaviour of an existing check with no mention to the operator. The locale test would have been pinned by a probe that falls back to C and prints English, which suggests git is unaffected when it is not.

**Limits:** one plan, one reviewer, five tasks. The reviewer's other findings (a missing test of the duplicate key, the gate step, a three-readme case) were not verified one by one; they were taken as plan text and will meet their own reviewers at task time.

**Index row:** | W-4 | 2026-11-12 | med | an Opus plan review with the code open, before the first dispatch | a correct implementation would have failed the plan's own first check test, and a behaviour change of an existing check would have shipped unannounced | validated |
