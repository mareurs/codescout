---
id: e74e1f5360a6b2d4
kind: bug
status: wontfix
title: Hint pilot paid preflight accepts stale or failed qualifications
tags:
- cluster/unclassified
closed: 2026-12-08
opened: 2026-11-04
owner: marius
severity: high
---

# BUG: Hint pilot paid preflight accepts stale or failed qualifications

## Summary
The uncommitted research controller could enter its paid-cell function using stale grader controls and unsuccessful scripted receipts. Found and reproduced before any paid call or credential read in this pilot.

## Class fit
Unclassified research-instrument admission defect. A file-existence and partial-field check stood in for successful, current qualification. It differs from product authority issues because it controls experiment admission on the host.

## Symptom (Effect)
The reviewer replaced one() with a no-op spy and observed main reach paid-0 despite exit_code=1, is_error=true, unknown_provider_cost=true and review-accepted.json containing only {}.

## Reproduction
Reviewer reproducer: /tmp/hfa-review-gates-20261104.py. Fixture: /tmp/hfa-gate-proof-x5k3ttol. Initial source snapshot and applied-mutation logs: /tmp/hfa-review-j9qna2u3/results.json. Research branch research/fixed-acceptance-population-20261101, tools/hint_authority_pilot/run.py (new, uncommitted).

## Environment
Linux, Python 3.14; isolated worktree /home/marius/.codex/worktrees/615e/codescout. No provider access in reproducer.

## Root cause
Initial main checked old baseline-grade.json/positive-grade.json exit codes, three qualification fields, and existence of a reviewer file. It did not bind evidence to current inputs or require successful terminal receipts. Measured 2026-11-04 by the independent review reproducer above.

## Evidence
The reviewer applied a mutation disabling paid preflight; the initial eight-test suite stayed green. The actual-entrypoint test added afterwards exercises stale-review rejection before one().

## Fix
Working-tree fix: audit.validate_preflight now requires v2 controls, four successful current receipts, actual hint/boundary evidence and an accepted review matching the current source/input fingerprint. main calls it before any paid attempt. Pending final fresh review and qualification.

## Tests added
Twelve Python tests currently pass, including the actual paid entrypoint with a launch spy, stale fingerprints, failed receipt fields, and unknown cost. Final applied-mutation recheck pending.

## Fix commit
None yet; research worktree only. No push requested.

## Triage (2026-12-08)

The original hint-authority pilot is retired on `experiments`. The archived study retains the original frozen controller and its follow-up qualification work. Keep this report as evidence for any future replay of that study.
