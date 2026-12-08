---
id: ebd3c17743cef534
kind: bug
status: wontfix
title: 'BUG: native phase executor accepts unregistered arm identities and silently launches low'
tags:
- cluster/unclassified
- effort-steering
- validation
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-10
owner: marius
severity: medium
---

# BUG: native phase executor silently accepts an unsupported arm

## Summary

NativeExecutor.execute validates runtime binding and continuation count but accepts arbitrary arm identities; every request launches at low effort. The existing phase dispatcher accepts onlyP/R, so this has not produced an experimental X result. Completing the planned ordinary L/X path requires an explicit role boundary.

## Class fit

Unclassified dispatcher-validation gap at a model-effect boundary. Unlike a mislabeled historical result, this is an observed mocked launch and a prospective baseline integration defect; no new actor trial has run.

## Symptom (Effect)

A direct request with arm=unregistered reaches external.launch and mutates prepared prompt/capture. A new fixed-X test also observes low passed to the mocked launch, because only the phase API had been implemented.

## Reproduction

ordinary-native-red.log:21unit tests run,2failures. The fixed-X test expects xhigh at the external launch boundary; the invalid-arm test expects rejection before launch/prompt mutation. The ordinary-low and existing phase tests run through the same API.

## Root cause

NativeExecutor.execute hardcodes effort=low and checks only whether arm isP to request a protocol submission. It has no supported-arm validation. run_phase correctly restricts its own callers toP/R.

## Evidence

cf66 source623811bb0 and new RED tests in test_native_executor.py; resident evidence-cohort-20261110/ordinary-native-red.log. No paid/provider call occurred. This does not reclassify previous xhigh studies, which used other launch paths.

## Fix

Implemented locally: accept exactly L/R/P/X; X maps to xhigh and the other registered roles to low. Invalid identities reject before prepared configuration or model effects. Ordinary L/X do not acquire protocol submissions. Default paid blocking, runtime binding and common context/capture checks remain. Source is uncommitted and under the current scoped independent review; actual CLI/wire effort delivery remains Task4 work.

## Tests added

Three new native-boundary unit cases cover fixed X, ordinary L and invalid identity. Original RED:21 tests with2 expected failures. GREEN:21/21. A calibrated applied mutation replay v2 first ran the21-test baseline, then downgraded X and removed unknown-role rejection in isolated copies:2 applied,2 killed by intended assertions,0 survived,0 invalid. Earlier v1 import errors are explicitly INVALID and retained; they are not kills. The existing explicit Docker-fixture protocol suite remained233 discovered/230 passed/3 native-input skips before the relay-profile extension. These mocked launch-argument checks do not replace actual CLI/wire qualification.

## Workarounds

Do not use the phase-only executor for an ordinary X baseline before the extension and native qualification.

## Resume

Finish the scoped independent review and source commit; then actual all-arm CLI/wire qualification and full campaign admission. No historical experiment is relabeled by this change.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
