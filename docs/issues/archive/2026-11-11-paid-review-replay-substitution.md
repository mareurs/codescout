---
id: '9fd5d1553ddd4fb7'
kind: bug
status: wontfix
title: Paid review correction accepts unrelated killed mutants under surviving IDs
tags:
- cluster/unclassified
- effort-steering
- evaluation-validity
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-11
owner: marius
severity: high
unverified: 'TRACKED d96c176fdac2802f: local bounded correction and exact survivor replays pass; current-source final gate/verification is running, no fix commit or experiments integration.'
---

# Unrelated killed mutants can satisfy original survivor replays

## Summary

The live paid_admission.verify_review correction loop checks survivor IDs and validates a killed mutation against current source, but does not compare the replay's source or mutation transformation with the original survivor. An unrelated killed mutation can therefore discharge an uncorrected survivor.

## Class fit

Provisionally unclassified: this is an evidence-identity substitution at the final experimental admission boundary. It differs from timeout credit because the replacement mutation is genuinely killed, but it is the wrong mutation.

## Symptom (Effect)

Independent reviewer WA-F04 used all11 actually observed mutation records and unchanged192-source map. It replaced survivors M01/M03/M04 with already-killed M02 bytes/log under their original IDs. Live verify_review returned valid_applied_mutants11, original_survivors3, bounded_correction_rounds1, although no correction or original survivor replay occurred.

## Reproduction

Preserved isolated reproduction /var/tmp/ep11-01a15/whole-admission-review-v1/replay_counterexample.py; explicit NON-AUTHORIZATION inputs/results under replay-counterexample/observed.json and invalid-resolution-counterexample.json. No paid run or actual authorization used the counterfeit result. M03/M04 also change source file; M01→M02 stays in runner.py, so matching only ID and source would still be inadequate.

## Environment

cf66 research/evidence-native-integration-20261110 at d7236b843a231b63f39e191ee6d85b27619d75a3 plus reviewed WIP. Exact reviewed target92c22a99ed15bca67ce88c688168967cb1ac40c062e779121b3efbe111706468.

## Root cause

verify_review checks the replay ID is in the survivor set and calls _observed_mutation with current source hashes. It does not bind the original surviving mutation/source delta to the purported replay.

## Evidence

Parent read the current verify_review and _observed_mutation bodies. Independent reviewer ran the real-evidence counterexample and retained raw result. The original three surviving guards remain uncorrected while review is in progress.

## Fix

One bounded correction after this review: require original source identity and the exact reviewed mutation transformation; reject same-file and cross-file substitution. Preserve original report bytes and replay each original survivor against the corrected tests.

## Tests added

None yet. Add negative consuming regressions for same-file mutation substitution and cross-file substitution, plus a genuine exact replay positive control.

## Resume

Paid admission stays closed. Await the completed ONE review, then correct and replay once; no re-review loop, merge or push.

## Events

### note — 2026-11-11T12:55:16Z — unknown
<!-- event {"id":"01M75ATJFQ5F4YG2FZYBZY6ZJX","kind":"note","created_at_ms":1794401716727,"author":null} -->

> ONE review completed. Canonical bounded correction /var/tmp/ep11-01a15/bounded-correction-v1/final/resolution.json preserves exact M01/M03/M04 hashes; all three assertion-level replays fail as expected with syntax0/no timeouts. Expanded corrected baseline216tests/29optional skips. Real replay-substitution counterexample now specifically rejects the original survivor mutation mismatch. Preliminary wrong-mock errors are retained separately and not used for admission. Final current-source verification v3 running.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
