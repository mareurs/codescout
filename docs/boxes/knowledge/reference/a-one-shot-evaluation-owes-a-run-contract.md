---
kind: entry
status: in-force
title: A one-shot evaluation owes a run contract
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-14
---

**Moved from the topic `eval-design` on 2026-12-14.** One of the seven classes promoted from the rule-tell review catches (2026-09-28); the entries of `quality/review-catches` cite it.

"Run once" is a property the runner enforces, not a promise the operator keeps. Nine rule-tell
catches were one runner contract missing one clause at a time, each found by a reviewer rather
than by a failure:

- **Reserve the output exclusively before spending**, keyed to the thing run: a marker beside
  the checkpoint, not a path the caller chose (`review-catches:RC-37`, RC-48).
- **Check cheap preconditions first**, before any model call or output file (RC-38).
- **Record what produced the verdict**: refuse a dirty tree, and write HEAD plus the sha256 of
  every file the verdict depends on (RC-47).
- **Fix the sample by construction, not by seed**: commit a deterministic extractor and an
  ordered manifest (RC-28).
- **Keep per-row evidence before aggregating**: each ballot, its verdict and its provenance
  (RC-10).
- **Fail durably**: write a crash record holding the traceback, partial rows and error texts
  before re-raising; record every refusal; write results through a temporary file and a rename
  (RC-46, RC-53).
- **Propagate status through every wrapper**: a script that ends on `echo` or a bare `wait`
  reports success whatever its children did (RC-44).

`docs/evals/data/2026-09-24-rule-tell/phase1b/step5_gate.py` implements the reservation,
precondition, provenance and durable-failure clauses, and its tests killed 109 of 109
mutations; start from its shape rather than from a blank file.
