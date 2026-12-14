---
kind: entry
status: in-force
title: Freeze the whole decision rule, per comparator, before any data
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-14
---

**Moved from the topic `eval-design` on 2026-12-14.** One of the seven classes promoted from the rule-tell review catches (2026-09-28); the entries of `quality/review-catches` cite it.

Pre-registering "the metric" leaves free the parts that actually decide a verdict. Rule-tell's
registrations left four open, and a reviewer found each: the audit size and its denominator
(`max(10%, 8)` gives 9.5 at 95 pairs, `review-catches:RC-29`); a shortcut prediction named
against one set while its rule was defined on another, with the probe's tokenisation unfrozen
(RC-33); a "not below" prediction marked *holds* at 7/8 beside a 9/10 comparator (RC-13); and
per-rule thresholds fitted on four positives (RC-20).

- Freeze the formula, the unit, the aggregation, the rounding and the invalid-answer policy,
  and name the set each prediction's rule is computed on.
- Check a comparative prediction against **each** comparator separately. Cells this small
  establish neither equivalence nor an effect, so say which one you are not claiming.
- Report the denominator beside every fitted threshold: four positives is a fragility
  statement, not a calibration.
- A validity gate that can send the verdict to INCONCLUSIVE (a judge gate, a spot-check
  floor) is part of the rule. Adding, removing or tightening one of its pass conditions
  after registration changes the rule, even before any data exists. Put a new check
  **beside** the gate, as a reported number (`review-catches:RC-55`).
