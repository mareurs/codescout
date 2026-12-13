---
kind: entry
status: in-force
title: 'Setup A/B study: What ran'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- Operator go: "write GO.json yourself and start the screen" (2026-11-01). Controller wrote GO.json (plan bdf4c33ec80d, registration 466a57feea7b, cap 50 / per-call 5 / reserve 5), token file `/home/marius/.config/s5/token` (the ~/.claude account).
- 24 bare runs (sonnet-5-5 and opus-5-5, 2 reps, 6 tasks), all scored, stop "plan complete", spent $10.95. Screen rows are CALIBRATION only: a comparison needs a fresh registration and fresh runs (cs / full arms were not built for live tasks).
- Pool v4 (final): obscura-412, -477, -414, -447, -390 (h4ckf0r0day__) + rust-lang__rust-analyzer-22789. Dropped before any model run: polars-28484 (grades OOM-killed at the frozen 8 GB limit), gitbutler-14920 (3 expected tests fail as uid 1000, control ran as root; one cause not isolated), rust-sdk-1021 (all 9 F2P exist only in the gold patch).

**Part of:** [[setup-a-b-study-stage-4b-live-rust-bare-arm-screen-finished]]
