---
kind: entry
status: dropped
title: 'Setup A/B study: Results (calibration; pass counts per 2 reps)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

| task | sonnet | opus |
|---|---|---|
| rust-analyzer-22789 | 1/2 | 2/2 |
| obscura-412 | 2/2 | 2/2 |
| obscura-477 | 0/2 | 0/2 |
| obscura-414 | 2/2 | 2/2 |
| obscura-447 | 2/2 | 2/2 |
| obscura-390 | 2/2 | 2/2 |
19 of 24 pass. Cost per run: sonnet $0.04–0.44, opus $0.18–1.99 (total $10.95). Ceiling again on 5 of 6 tasks.

**Part of:** [[setup-a-b-study-stage-4b-live-rust-bare-arm-screen-finished]]

## Closed

Archived 2026-12-14 at the operator's word. A working note of the Setup A/B study, idle since 2026-11-10; its harness left experiments in 89b895005 and its data (47 GB) stays in /home/marius/work/claude/setup-ab-data. The result is kept in setup-a-b-eval-codescout-vs-bare-vs-full-stage-3-complete; what ran, the methodology facts and the open items are kept in the three setup-a-b-study entries of the same names.
