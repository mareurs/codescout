---
kind: entry
status: in-force
title: 'Hint channel slices 1-2: Traps paid for'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 edited:title codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- The controller does not fix findings itself; every task is review-gated, a reviewer that RUNS code finds what reading does not (the scanner and the hook text filter both hid false-positive classes that only a run showed).
- A claim in a summary of an earlier task can contradict that task's own data (a 2 MiB stdout listed as a failure mode that relocated): check summaries against the raw output.
- Shared checkout index holds peers' staged files: commit by pathspec (`docs/conventions/shared-checkout-commit-sequence.md`), never bare `git commit`.

**Part of:** [[harness-delivered-hints-slices-1-and-2-state-and-resume]]
