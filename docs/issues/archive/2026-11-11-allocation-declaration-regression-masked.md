---
id: '8ab74c4e09cbb0ad'
kind: bug
status: wontfix
title: Allocation declaration equality is masked by the commitment mismatch test
tags:
- cluster/unclassified
closed: 2026-12-08
opened: 2026-11-11
owner: marius
severity: medium
unverified: Local/uncommitted research regression; no shared-main integration claimed. Final192-input verification, independent binding, exact correction replay and seven-proof preflight are verified and preserved.
---

# BUG: Allocation declaration equality is masked by the commitment mismatch test

## Summary

Fresh review observed exactH10 survive all79focused tests after removing only `declared proposed allocation == 78` from verify_accounting. The current guard is present; this is a regression coverage hole, not an observed incorrect production admission.

## Class fit

Unclassified test-rigor defect. A negative fixture alters two independently checked fields, so the second guard masks removal of the first. This differs from the paired prospective-ceiling gap: the historical and actual computed commitment can remain correct while the declared allocation alone is false.

## Symptom (Effect)

The existing old38test changes both allocation38and commitment47.25, so the commitment equality still rejects H10. An independent probe written after observing survival changes only declared allocation77while retaining correct commitment87.25: baseline rejects, H10 accepts. Actual independent-H10.log exits1; no timeout. Full staged census12valid/10killed/2survived remains preserved.

## Reproduction

Read /var/tmp/ep11-01a15/headroom-admission-review-v1/{stage-a-results.json,independent-boundaries.json,independent_boundary_tests.py}. Apply only exact H10bytes to an isolated copy and run the original79focused tests, then the independent probe. Do not modify current192source bytes while gate is running.

## Environment

cf66 financial headroom revision, tests around AccountingAdmissionTests in test_paid_admission.py. Final independent target is pending real runtime/gate closure; no paid authorization exists.

## Root cause

The negative test changes declared allocation and total commitment simultaneously. Observed survival demonstrates that it never discriminated the declaration guard.

## Fix

Local test-only correction is applied in the parent suite: test_only_declared_allocation_can_disagree_with_matching_commitment. No production guard changed. Exact original H10bytes were replayed after the new test was added: syntax exits0, tests exit1 by the intended missing-ValueError assertion, no timeout. Corrected focused baseline81passes. All original12mutant observations remain unchanged:10killed/2survived; the later exact kills are separate correction evidence.

Fresh final v4 closes418protocoltests(3skips),108lifecycle,1392exact-evaluator and all5gate lanes. All192before/after/current source hashes match; verification SHA0b70d4e2d618a9f123453e29764b9688c38f9f15b2ef35c6aef2dff03301b0ab. Pending resolution lives at /var/tmp/ep11-01a15/headroom-bounded-correction-v1/pending-resolution.json and has no final report/target binding yet. No commit, production weakening or paid launch.

## Tests added

test_only_declared_allocation_can_disagree_with_matching_commitment is now in the existing AccountingAdmissionTests parent suite. It was written after actual independent survivor observation. Both exact H09/H10replays fail by the intended assertions, while the81test baseline passes. Independent staged probes remain retained as the original discovery evidence.

## Resume
**Final local evidence now CLOSED:** Independent report SHA826ef9fbded9af5f798849ecd18235a203d7f936c5584229e92705db52793166 observes both exact replay kills and adds no Important finding. ONE correction is bound in resolution.json SHAa896e2ee992d9300106b869500a112c65eed8ccba1d44fee894a6cb7a18f6d72 to target29ecc6ff9213b1116a096131c8b4d231faea87b3619d04de7f041bc32188f2e4. Actual seven-group preflight SHA2bea752f4570fa94e7097c3ea0f52a70460b23c8710bf6cc44b56df4a3110a77 has ready/paid_ready true. Complete reopened archive plus independent192-input consumer retain this evidence under MAIN evidence/headroom-admission-20261111. Earlier pending-binding prose below is historical; local/uncommitted integration caveat remains.

**Current 2026-11-11 15:29UTC:** Local correction and final checks are verified. Earlier pending statements describe the filing checkpoint; final independent binding/integration remain open.


2026-11-11: file immediately in MAIN as requested. Preserve all survivor artifacts and original counts. No new provider call or private outcome.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
