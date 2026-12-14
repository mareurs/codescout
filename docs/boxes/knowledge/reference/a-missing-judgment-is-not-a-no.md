---
kind: entry
status: in-force
title: A missing judgment is not a NO
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-14
---

**Moved from the topic `eval-design` on 2026-12-14.** One of the seven classes promoted from the rule-tell review catches (2026-09-28); the entries of `quality/review-catches` cite it.

A row, group or cell that was never scored is **absent**, and an absent verdict read as "did not
fire" is the most flattering error an eval can make: it lowers every false-positive count and
nothing errors. Rule-tell shipped it three times. A scorer accepted incomplete rule sweeps and
scored a partial group as a clean text (`review-catches:RC-1`); another accepted rows files
missing whole case/side texts and reported zero incomplete groups (RC-9); and two gate
predictions would have counted an unjudged or errored cell as "did not fire" (RC-50).

- Before any metric, check the **expected** population (every case, side and rule the design
  names) for membership and uniqueness, not the grid of whatever happens to be present.
- Carry "not judged" and "errored" as their own states through aggregation, and make every
  reader of a cell refuse one that was not judged.
- This is § *Before believing any count*'s denominator rule one level down: there it was runs
  that died before logging, here it is cells inside runs that did log.
