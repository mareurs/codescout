---
kind: entry
status: in-force
title: A threshold decision is only as sound as the numbers it compares
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-14
---

**Moved from the topic `eval-design` on 2026-12-14.** One of the seven classes promoted from the rule-tell review catches (2026-09-28); the entries of `quality/review-catches` cite it.

Four rule-tell catches sat in the arithmetic under a verdict rather than in its logic:

- **Saturation ties.** `sigmoid(z/T)` is exactly 1.0 in float64 once z/T passes about 36.8, so
  "the first unit with the highest P" quoted an innocent sentence on a tie. Choose by the raw
  logit and record ties (`review-catches:RC-45`). A positive whose score exactly ties a clean
  text cannot be separated by any threshold on that rule (RC-11).
- **NaN.** A decision written as "NO if p < t" returns YES on NaN. Refuse non-finite values
  before comparing (RC-52).
- **Same path.** Compute the scores a verdict reads on the path parity verified: the gate
  scored in worker threads while parity was checked in the main thread (RC-51).
