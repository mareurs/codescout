---
id: dd872b6d795ecc02
kind: bug
status: wontfix
title: Prospective budget ceiling guard lacks an independent regression
tags:
- cluster/unclassified
closed: 2026-12-08
opened: 2026-11-11
owner: marius
severity: medium
unverified: Local/uncommitted research regression; no shared-main integration claimed. Final192-input verification, independent binding, exact correction replay and seven-proof preflight are verified and preserved.
---

# BUG: Prospective budget ceiling guard lacks an independent regression

## Summary

Fresh financial-admission review observed exact mutationH09 survive all79focused campaign/paid-admission/runner tests. It removes only `allocated <= ledger ceiling` from verify_accounting. Production currently retains the guard; no current incorrect admission was observed.

## Class fit

Unclassified test-rigor defect. A budget guard exists but its removal is not detected by the focused suite, because cases do not isolate a valid historical balance whose proposed new allocation crosses the ceiling. Unlike the paired declaration issue, this concerns the prospective financial safety boundary.

## Symptom (Effect)

Reviewer applied12valid non-equivalent mutations:10killed/2survived. H09 syntax passed and its79tests passed. Only after observing survival, the reviewer wrote an independent discriminating probe: history5.25plus unknownhold4 remains below87.24, but adding78requires87.25. Baseline rejects; exactH09 accepts and the new probe fails. Root read the actual staged result and independent boundary evidence.

## Reproduction

/var/tmp/ep11-01a15/headroom-admission-review-v1/stage-a-results.json and independent-boundaries.json. Independent test source independent_boundary_tests.py, actual H09 log independent-H09.log. Original survivor logs remain unchanged. Repeat only on an isolated copy, never on the current tree while its gate runs.

## Environment

cf66 research branch, source snapshot192files, proposed stage1-headroom-v2. Review stageA has no final target or paid authorization. Native scripted qualification and local-OpenSSL gate are still running.

## Root cause

Coverage gap: historical-ledger validity and proposed-allocation ceiling need independent inputs. A test that already violates a preceding accounting guard cannot establish this later guard.

## Fix

Local test-only correction is applied in the parent suite: test_proposed_allocation_alone_crosses_otherwise_valid_ceiling. No production guard changed. Exact original H09bytes were replayed after the new test was added: syntax exits0, tests exit1 by the intended missing-ValueError assertion, no timeout. Corrected focused baseline81passes. All original12mutant observations remain unchanged:10killed/2survived; the later exact kills are separate correction evidence.

Fresh final v4 closes418protocoltests(3skips),108lifecycle,1392exact-evaluator and all5gate lanes. All192before/after/current source hashes match; verification SHA0b70d4e2d618a9f123453e29764b9688c38f9f15b2ef35c6aef2dff03301b0ab. Pending resolution lives at /var/tmp/ep11-01a15/headroom-bounded-correction-v1/pending-resolution.json and has no final report/target binding yet. No commit, production weakening or paid launch.

## Tests added

test_proposed_allocation_alone_crosses_otherwise_valid_ceiling is now in the existing AccountingAdmissionTests parent suite. It was written after actual independent survivor observation. Both exact H09/H10replays fail by the intended assertions, while the81test baseline passes. Independent staged probes remain retained as the original discovery evidence.

## Resume
**Final local evidence now CLOSED:** Independent report SHA826ef9fbded9af5f798849ecd18235a203d7f936c5584229e92705db52793166 observes both exact replay kills and adds no Important finding. ONE correction is bound in resolution.json SHAa896e2ee992d9300106b869500a112c65eed8ccba1d44fee894a6cb7a18f6d72 to target29ecc6ff9213b1116a096131c8b4d231faea87b3619d04de7f041bc32188f2e4. Actual seven-group preflight SHA2bea752f4570fa94e7097c3ea0f52a70460b23c8710bf6cc44b56df4a3110a77 has ready/paid_ready true. Complete reopened archive plus independent192-input consumer retain this evidence under MAIN evidence/headroom-admission-20261111. Earlier pending-binding prose below is historical; local/uncommitted integration caveat remains.

**Current 2026-11-11 15:29UTC:** Local correction and final checks are verified. Earlier pending statements describe the filing checkpoint; final independent binding/integration remain open.


2026-11-11: confirmed observed survivor; parent correction pending, no paid run. Keep original mutation census10killed/2survived; report later exact replay separately.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
