---
id: a6e928c45d726463
kind: bug
status: wontfix
title: Paid review admission credits timed-out mutation records as valid kills
tags:
- cluster/unclassified
- effort-steering
- evaluation-validity
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-11
owner: marius
severity: high
unverified: 'TRACKED d96c176fdac2802f: local WIP correction passes consuming regressions; final gate and whole-admission review pending.'
---

# Timeout records can supply review mutation credit

## Summary
The new host-only paid-admission verifier accepts any nonnegative integer test exit as a valid applied mutation and treats positive exits as killed. It does not inspect explicit timeout flags. This can admit fewer than eight valid observed mutation runs.

## Class fit
Unclassified: review evidence validity. Related to the earlier capture-mutation timeout attribution issue1a1910f5848939c3, but this defect is in the newly added paid_admission._observed_mutation boundary and needs its own correction.

## Symptom (Effect)
A concrete synthetic review fixture with eight records, one changed to test_exit_code124/timed_outtrue, is accepted as eight valid applied mutants. The flag and result are injected test data; no claim is made that a real review or real mutant timed out. No final reviewer has been dispatched and no paid repair launched.

## Reproduction
The retained /var/tmp/ep11-01a15/review-timeout-before.log contains the actual call to verify_review through ReviewAdmissionTests.invoke. It returned valid_applied_mutants8 despite the explicit timeout record.

## Root cause
_observed_mutation requires syntax exit0 and test exit>=0, then maps exit>0 to killed. Timeouts, encoded fatal statuses and a timed-out baseline need explicit exclusion from valid credit.

## Evidence
Current symbol body read, actual consuming verifier reproduction executed. This is outside the frozen actor runtime; the full scripted qualification is unaffected.

## Fix

Implemented locally in the host-only verifier. A valid mutation now requires syntax exit0, explicit syntax_timed_outfalse and timed_outfalse, and a normal integer unittest/pytest result0or1. Other status codes and missing timeout evidence are retained without credit. The unmutated baseline also requires explicit timed_outfalse. The final review brief records these fields. No actor runtime, task, budget or prior source/output was changed.

## Tests added

Consuming regressions first observed seven failures on the old guard: timeout124, syntax timeout, encoded fatal137, absent mutation timeout flag, absent syntax-timeout flag, baseline timeout and absent baseline-timeout flag. After correction the full28-test admission suite passes (review-timeout-green.log); these seven are added negative subcases, not seven separately counted tests. git diff --check passes. No actual final-review mutant is claimed from these synthetic guard fixtures.

## Resume

Local correction complete; final queued direct checks/project gate and the one whole-admission review remain outstanding. Full qualification continues on unchanged actor runtime; do not restart it for this host-only correction. Source remains uncommitted under the current hold.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
