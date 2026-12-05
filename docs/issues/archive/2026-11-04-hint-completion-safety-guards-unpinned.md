---
id: '3c4fdc7d2d140a33'
kind: bug
status: fixed
title: Matched completion driver safety guards lack direct regression coverage
tags:
- cluster/unclassified
closed: 2026-11-04
opened: 2026-11-04
owner: marius
severity: medium
---

# BUG: Completion-driver guard tests omit direct preflight and stop paths

## Class fit

Unclassified load-bearing experiment test-coverage gap. The wrapper currently implements the safety checks, but the five-test suite cannot discriminate their removal. This differs from the host-canary predicate defect: the existing wrapper explicitly checks a real host witness, while these tests do not reach that guard.

## Evidence

Fresh independent review actually applied13 mutations before requesting coverage changes:7 killed,6 survived all5 tests. Survivors: trust terminal's own identity instead of receipt SID; ignore driver hash; ignore plan hash; remove real-host-canary guard; skip qualification validation; ignore transport failure and campaign exhaustion. Evidence /tmp/hfa-completion-review/mutation-results.json. Reviewed wrapper SHA36519026b390aba010244a79a95407d6a4cbe6b038add2aceb07ca19c01a5cd6, research worktree615e tools/hint_authority_completion/driver.py. No implementation defect was found, and no paid call was made.

## Fix

Implemented direct temporary-root preflight fixtures with individually invalid driver/plan/review bindings, missing/changed real host canary, stale qualification, missing hint and failed oracle control. Added wrong-session terminal, separate transport/campaign-stop cases and an actual historical4terminal+prior ledger/tamper fixture. Current9/9 tests pass. Reviewer reapplied all6 exact observed survivors after these tests:6killed,0surviving; production driver bytes unchanged and scoped review approved. Durable proofs docs/research/data/2026-11-04-hint-completion-mutations-initial.json and -recheck.json. Full isolated-worktree ./scripts/gate.sh --check @bg_00000029 exited0 with PYTHON_LIGHT/FMT/CLIPPY/LEAN/DEFAULT all0, subject to its stated heavy-Python/server-stack/ONNX exclusions. Local source commit083d95a8b28e55fc3ad5a11caf7cc9b40969bd60 contains both new wrapper/test files; V is clean. This fixes these observed regression-coverage gaps only; lifecycle issue [[2026-11-04-hint-worker-turn-exit-masks-pending-verification]] remains open.


## Fix provenance

- **SHA:** `083d95a8b28e55fc3ad5a11caf7cc9b40969bd60` (`research/fixed-acceptance-population-20261101`; local, not integrated)
- **patch-id:** `e1067ad36f18bfb8d91d0a80c464d3b09eb206c5`
