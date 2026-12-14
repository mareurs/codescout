---
kind: entry
status: in-force
title: A control isolates exactly what it varies
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-14
---

**Moved from the topic `eval-design` on 2026-12-14.** One of the seven classes promoted from the rule-tell review catches (2026-09-28); the entries of `quality/review-catches` cite it.

Two rule-tell controls were read as isolating one mechanism while varying something else. A
judge-channel control compared 412 against 412 tokens to show that synced skills add nothing,
but both directories had synced them, so it removed nothing (`review-catches:RC-39`; the
blocked-sync control in `90e0965d` did). And a diagnostic arm taken through a procedure that
refits both temperatures and thresholds was said to control "the threshold half" (RC-18): it
controls their combination.

- Before reading a control, write down the one thing it removes, then check that the treatment
  side still has it and the control side does not.
- A control taken through a procedure that refits several things controls their combination,
  never one of them.
