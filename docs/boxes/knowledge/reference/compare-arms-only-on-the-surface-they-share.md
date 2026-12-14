---
kind: entry
status: in-force
title: Compare arms only on the surface they share
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-14
---

**Moved from the topic `eval-design` on 2026-12-14.** One of the seven classes promoted from the rule-tell review catches (2026-09-28); the entries of `quality/review-catches` cite it.

Arms that were each filtered, pruned or derived separately differ by their filters as well as by
their treatment. Rule-tell met this four times: arms compared on final pass/fail after each
pruned its own heads (`review-catches:RC-17`, which became the registered common menu); two
generators' test sets filtered independently, breaking their pairing (RC-32); a top-up sized to
reach 50 before the final filters, which could still fall short after the freeze (RC-35); and a
derived input, the intersection over nine runs, never checked against its derivation, with the
pooled results never checked to share it (RC-49).

- Compute the shared surface (the heads both arms keep, the ids that survive in both sets) and
  read the causal comparison only there, with each arm's own-surface result beside it.
- Size anything that must survive filters from what survives **every later** filter.
- Check a derived input against its derivation where it is used, and check that everything
  pooled was computed on it.
