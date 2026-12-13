---
kind: entry
status: in-force
title: 'Setup A/B study: Methodology facts to disclose in any write-up'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- Relaxed gate and pools were chosen AFTER seeing the controls; pool reductions (polars, gitbutler, sdk) and the F2P presence rule (F2P kept iff in the control base log or named as a whole word in the test patch's added lines; obscura-447 kept 2 of 3) were decided after build/grade attempts and BEFORE any model run.
- Leak gate: needles (shingles only) baselined against the tool layer `/opt/sab` (6 shingles dropped for obscura-390); Dockerfile scrubs ignored/untracked non-target files (rust-analyzer: test-output.log) and unreadable /tmp debris; FIFOs skipped and recorded.
- rust-analyzer-22789 keeps `* -text` for 3 CRLF blobs; run.py's patch capture strips CRs, so an agent edit to crates/hir-def/src/nameres/tests/imports.rs, crates/proc-macro-srv-cli/README.md or crates/proc-macro-srv/src/bridge.rs grades "patch does not apply" = grader error = infra-other = batch STOP + latch (not a single lost run). Did not occur.
- run.py does NOT re-verify a screen registration: run `python3 -B freeze_screen.py check` (tools/setup-ab-eval, same SAB_DATA) right before GO.json and before every restart.
- Grading as uid 1000, 8 GB, --cap-drop ALL; control had run as root.

**Part of:** [[setup-a-b-study-stage-4b-live-rust-bare-arm-screen-finished]]
