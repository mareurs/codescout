---
kind: entry
status: dropped
title: 'Gate speed measurements (2026-11-01): Where the gate time goes (full gate, experiments e090efdfb, heavy load)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

TOTAL=2007 s: PYTHON=139 FMT=4 CLIPPY=75 LEAN=272 (56 compile) DEFAULT=1517 (96 compile). The default lane's lib unit-test binary alone: 1353 s for 8185 tests. Compile is NOT the main cost.

**Part of:** [[gate-speed-measurements-2026-11-01]]

## Closed

Archived 2026-12-14 at the operator's word. A measurement of the gate of 2026-11-01 (2007 s with libtest, 500 s with nextest, under heavy load). scripts/gate.sh has been rewritten since (a leased slot pool, a lean and a default lane), so the numbers no longer describe it.
