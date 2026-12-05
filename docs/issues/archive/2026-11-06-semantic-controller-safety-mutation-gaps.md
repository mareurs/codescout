---
id: '55cc3a4716961776'
kind: bug
status: fixed
title: Semantic-contract controller suite misses seven applied safety mutations
tags:
- cluster/unclassified
- research
- semantic-contract
closed: 2026-11-06
no_fix_commit: Private versioned experiment orchestration; code/tests and immutable v1 plus post-review v2 registration preserved under /home/marius/.cache/codescout-resident/codescout/semantic-contract-controller-20261106
opened: 2026-11-06
owner: marius
severity: medium
---

# BUG: Semantic-contract controller suite misses seven applied safety mutations

## Summary
The private controller's original 22-test suite stays green after seven independently applied safety mutations. These are observed missing regression guards, not claims that the original guards are absent.

## Class fit

Unclassified regression-coverage defect: the suite never observes seven safety behaviors at their actual call sites or with a discriminating input. This is not [[ic-16-assertion-that-cannot-fail:IC-16]]'s literal assertion-with-no-failing-input mechanism: the existing assertions can fail for other inputs; the missing behaviors lack their own assertions. The actual original guards are present.

## Symptom (Effect)
M01/M02 omit readonly/plugin verification in real_backend.py:46-51; M03 omits immutable checks in campaign.py:113; M05 drops receipt/reconciler cost equality at campaign.py:142; M11 drops independent absence at campaign.py:154; M12 drops candidate SHA equality at campaign.py:151; M13 omits native validation at campaign.py:119. Each mutant passes all 22 tests.

## Reproduction
Run python3 -B /tmp/semantic-contract-controller-review-20261106/run_suite.py /tmp/semantic-contract-controller-review-20261106/mutants/M01 and analogously M02/M03/M05/M11/M12/M13. Exact frozen replacement bodies are in mutation-population.json. Baseline also passes 22.

## Environment
Private source /home/marius/.cache/codescout-resident/codescout/semantic-contract-controller-20261106. Baseline campaign SHA256 997bda59edf8c1df48c0ef890fe152db69eb74e998db02fa3bd4e7f6db91bf69; real_backend SHA256 8383f695f2492e1f0ff7c014d8bfadeb603ed93d186f9918cc128d4a5176b4b4. Source worktree untouched.

## Root cause
test_real_backend.py:20-34 calls verify_readonly directly and never Readiness.validate_shared. test_campaign.py:140-219 lacks cost disagreement, same-length patch drift, negative cleanup return, immutable input drift and validator-call-site controls.

## Evidence
/tmp/semantic-contract-controller-review-20261106/mutation-results.json and each mutants/Mxx/suite-result.json, suite.log. Frozen population 14: 7 killed, 7 survived. Kill evidence includes 8 assertion failures plus 9 behavior errors; no import/syntax harness errors.

## Hypotheses tried
Applied mutations on fresh independent source copies before any fix. No source mutation in originals.

## Fix

test_review_v2.py adds observed behavioral assertions for the seven surviving guard deletions. All frozen fourteen mutations were actually reapplied on copies, not assessed from a coverage argument.

## Tests added

Original review: 22 tests passing, fourteen applied mutations: seven killed / seven survived. One offline fix pass: 32 tests passing; the same fourteen exact mutations reapplied: fourteen killed / zero survived. New counterexample tests first observed six assertion failures against the original engine. Logs: /home/marius/.cache/codescout-resident/codescout/semantic-contract-controller-20261106/review-tests-red.log, review-suite-green.log and fix-pass-results.json. Updated real read-only preflight @bg_0000011f closed exit 0 with paid admission correctly false and no real arm started. No paid behavior or efficacy claim.

## Workarounds
Keep paid admission false.

## Resume

This bounded private-controller defect is fixed. Paid integration still requires qualified grader/public policy/controls and a concrete paid adapter; no model run was launched.

## References
Plan 7b38d45d1bb07e12; review source/evidence root /tmp/semantic-contract-controller-review-20261106.
