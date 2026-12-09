---
kind: entry
status: promoted
title: Measuring the predicate family before fixing converged where four rounds of fix-then-discover did not
closed: 2026-08-24
created: 2026-08-24
entry_kind: win
status_since: 2026-08-24
archived: 2026-12-01
---

## W-5 — Measuring the predicate family before fixing converged where four rounds of fix-then-discover did not

**Valid:** dated 2026-08-24

**Observed:** 2026-08-23/24, the hidden-information eval's fixture (Task 2 of
`docs/superpowers/plans/2026-08-23-hidden-information-eval.md`). Six fix rounds against one
property: *no mechanical filter over the generated tree may isolate the 12 truth sites from
the ~157 filler files.*

**Pattern:** When a generated artifact must be indistinguishable from hand-authored content,
do not patch the discriminating channel you were told about. **Add predicates covering the
whole category to a measuring instrument first, re-run the sweep, and aim the fix at the
measured result.**

**Counterfactual, with the rounds as the evidence:**

| round | brief said | outcome |
|---|---|---|
| 1 | close filename + length | closed those two; name-shape appeared |
| 2 | drop the `_<k>` suffix | closed it; docstrings / annotations / uniqueness appeared |
| 3 | make the style distributions overlap | closed five channels; token frequency + signature vocabulary appeared |
| 4 | close token + signature | closed those; **body AST shape** appeared |
| 5 | **add body-shape predicates, THEN widen** | category closed in one pass |
| 6 | same method, literal-value rarity | closed; stratified null p 0.042 → 0.250 |

Rounds 1-4 each closed exactly the list they were handed and surfaced the next channel.
Rounds 5 and 6 named the *mechanism* rather than the symptom and closed the category. The
controller's own briefs are the confound: round 2's brief ("drop the suffix") was a symptom
instruction and produced a symptom fix.

**Confirming data points:**
1. Round 5 — body-shape predicates added before any generator change; reopening the fix
   (`DECORATE_P = 0.0`) measures lift **8.45** at 0.93 hand-authored precision against
   **1.51** at 0.18 after. One pass.
2. Round 6 — same method on literal-value rarity; the leaking OR went 6 files / 4 of 12 /
   lift **9.39** → 76 files / lift **1.67**, and stratified null p moved 0.042 → 0.250
   **with no bar moved to achieve it**.

**Impact:** high — four rounds of controller and implementer time, roughly 1.5M subagent
tokens, spent closing channels one at a time before the method changed.

**Promote-when:** promoted 2026-08-24 to codescout memory `eval-design` § *Generated
fixtures leak by authorship*, together with the family/combination/null-control method.

**Status:** promoted-to-permanent-docs

**Promoted to:** codescout memory `eval-design` § *Generated fixtures leak by authorship*

**Index row:** | W-5 | Measuring the predicate family before fixing beat four rounds of fix-then-discover | promoted-to-permanent-docs |
