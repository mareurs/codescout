---
id: b9edc81de8b6954a
kind: bug
status: wontfix
title: Policy output-section tests miss stderr recognition and Checking boundary mutations
tags:
- cluster/unclassified
closed: 2026-12-08
opened: 2026-11-07
related:
- '7ee0a86c16915ff6'
severity: medium
---

# Policy output-section branch mutations survive

## Summary

The new diagnostic-attribution tests do not detect removal of stderr section recognition or removal of the Checking resume boundary. These are observed independent mutations against frozen add2 policy SHA256 5f02b92beb65ea631fd647993907536e88dad0fcb90ffc2b7c6882b24a1cd3d0, not inferred gaps.

## Class fit

Unclassified regression-coverage defect in new policy section attribution. Separate branches of the new matcher can be removed while the relevant suites remain green. This differs from the existing attribution defect because the source baseline implements these branches correctly for their stated synthetic inputs; the missing protection is in the tests.

## Evidence

Review root: /home/marius/.cache/codescout-resident/codescout/semantic-contract-policy-review-20261107/independent-delta-review. prepare.py preserved a baseline and fresh R01/R02 source copies. edit_code changed only compiler_diagnostic in each mutant. run_case.py checks imported absolute paths and hashes, asserts every other copied source file matches baseline, and checks the complete mutated file equals exactly one specified substitution.

Baseline and each mutant independently run test_grade_policy, test_multilang_grade and test_audit_reparse: 71 tests and 67 observed subtests, zero failures/errors/skips. Two applied mutations, zero killed, two survived. The scope is these three suites, not the parent full gate or other mutations.

R01 replaces (?:stdout|stderr) with stdout at tools/setup-ab-eval/grade_policy.py:53. A captured unselected stderr error[E0425] changes from baseline valid/pass=true to mutant valid=true/pass=false/kind=compile_failure. Mutant SHA256 ed1cd5bac3453ccf48c8d7a088d58d2a51c70c7d96376c1df30a4dde0fd5de19.

R02 removes Checking from Compiling|Checking|Running|Doc-tests at tools/setup-ab-eval/grade_policy.py:58. The synthetic later Checking boundary followed by a real compiler diagnostic changes baseline compile_failure to mutant pass=true despite the failed step. Mutant SHA256 e9f86055257631e84a11e3b98725856ff6a59f6d238da907bc086b4ec62878bc. The boundary design itself remains under review: nested tool output can mimic runner boundaries, so retaining this branch should not substitute for resolving issue7ee0a86c16915ff6.

Full files, before manifests, import hashes, test logs and actual policy outcomes are in {baseline,R01,R02}/{source,before.json,test.log,result.json}. Relevant tests: tools/setup-ab-eval/test_grade_policy.py:154 and :216.

## Reproduction

Run python3 /home/marius/.cache/codescout-resident/codescout/semantic-contract-policy-review-20261107/independent-delta-review/run_case.py R01 or R02. Each exits zero with the specified regression present. All counterexamples are source-bound synthetic data; no private candidate grades, Docker, model or native control was used.

## Fix

Not changed during read-only review. Reported survivors to parent before any test change. Add discriminating cases for supported captured headers and legitimate post-section boundaries after resolving the boundary-attribution ambiguity, then observe these exact applied mutants fail.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
