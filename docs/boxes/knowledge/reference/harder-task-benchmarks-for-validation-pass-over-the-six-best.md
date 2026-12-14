---
kind: entry
status: dropped
title: 'Harder-task benchmarks for: Validation pass over the six best repos (gh + git only, 2026-11-04; no build, no model)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

Script: job tmp `pool_validate.py`; output `.../pool-feasibility-2026-11-04/validated.json`. Scope: nushell, rust-analyzer, obscura, zellij, uv, ruff candidates with >= 3 Rust source files, >= 1 test path, issue created after 2026-07-01 (116 PRs). Checks per PR: single linked issue, issue is not a PR, bug-like text or label, no feature label, title not chore/docs, issue body >= 250 chars, test hunks add test fns or asserts (not snapshot-only), 15-500 Rust source lines, 3-15 files, lexical overlap of added test words with the issue text.
- Result: 40 PRs clean with all checks; 54 if the overlap check is dropped (see below): nushell 16, obscura 15, zellij 7, rust-analyzer 6, uv 6, ruff 4. Excluding obscura: 39; of those, 19 touch >= 5 Rust source files (nushell 9, rust-analyzer 3, ruff 3, uv 2, zellij 2). ruff#28694 "Ruff 0.17" is a tracking/release PR that slipped through and must be dropped by hand.
- CALIBRATION FINDINGS (checked against the five screen tasks, all of which are July-2026 PRs with July-2026 issues, so they were fresh): (1) the overlap heuristic does NOT detect an under-specified test: obscura-477 (known under-specified) scores 0.19, between 412 at 0.21 and 447 at 0.14, which every run passed; only 414 stands out at 0.76. Do not use lexical overlap as a gate; the 52 'low-overlap' flags are noise. (2) Recall is poor: 4 of the 5 screen PRs (390, 412, 447, 477) are missing from the candidate set, most likely because GitHub did not register their issue link as a closing reference, so the `linked:issue` filter drops real tasks. The 116 is a lower bound. (3) Freshness did not prevent the ceiling: the five fresh obscura tasks were passed 19/24 by two models.
- STILL NOT ESTABLISHED for any candidate: a test that fails before the fix and passes after; a buildable pre-fix commit; an issue that specifies the behaviour the test asserts (needs a human or an agent read, since lexical overlap fails). These need a build-and-run stage like the Live control (docker, no model spend) and a manual read of each issue against its test.
- Obscura is probably the wrong repo to mine for difficulty: its five fresh tasks saturated; obscura#414 is already in the screen pool.

**Part of:** [[harder-task-benchmarks-for-code-intelligence-tool-evaluation]]

## Closed

Archived 2026-12-14 at the operator's word. A working note of the Setup A/B study, idle since 2026-11-10; its harness left experiments in 89b895005 and its data (47 GB) stays in /home/marius/work/claude/setup-ab-data. The result is kept in setup-a-b-eval-codescout-vs-bare-vs-full-stage-3-complete; what ran, the methodology facts and the open items are kept in the three setup-a-b-study entries of the same names.
