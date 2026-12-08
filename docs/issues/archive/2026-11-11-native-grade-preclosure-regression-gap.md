---
id: a2c3778537bda26b
kind: bug
status: wontfix
title: Native grading tests do not pin closure before private subprocess entry
tags:
- cluster/unclassified
- effort-steering
- test-rigor
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-11
owner: marius
severity: medium
unverified: 'TRACKED d96c176fdac2802f: local bounded correction and exact survivor replays pass; current-source final gate/verification is running, no fix commit or experiments integration.'
---

# Native grading tests do not pin closure before private subprocess entry

## Summary

Removing only the first NativeCampaignBackend.grade self._closed() call survived all 10 test_native_campaign tests, including test_private_grade_before_batch_closure_refuses_without_subprocess. The later closure call remains, so the missing protection concerns ordering before the irreversible private evaluator invocation.

## Class fit

Provisionally unclassified. This is an observed mutation-survival gap in experiment admission infrastructure rather than a demonstrated incorrect live verdict. The specific load-bearing call site, not a sibling helper, was mutated.

## Symptom (Effect)

The focused suite stays green after weakening this boundary. This weakens the evidence supplied by that suite; it does not establish that the current guard is absent.

## Reproduction

Independent whole-admission reviewer /root/whole_admission_review_20261111 applied M03 on an isolated physical copy. Syntax exit 0 and test exit 0, with both timeout flags false. Commands, raw outputs, original and mutated bytes are retained under /var/tmp/ep11-01a15/whole-admission-review-v1/mutations/M03/; original descriptors will be bound in the final review report.

## Environment

Review target 92c22a99ed15bca67ce88c688168967cb1ac40c062e779121b3efbe111706468; source worktree cf66, branch research/evidence-native-integration-20261110, HEAD d7236b843a231b63f39e191ee6d85b27619d75a3 with reviewed WIP.

## Root cause

A focused regression does not distinguish the altered call-site behavior. Await the completed review for the precise masking path.

## Evidence

Reviewer finding WA-F02; applied mutation M03; parent inspected the current source guard. No paid/provider call or live mutation was used.

## Fix

Planned after the ONE review completes: Build otherwise valid native capture/private evidence, break only batch closure, and assert that no private subprocess/request publication occurs. Include exact survivor replay in the single bounded correction.

## Tests added

None yet. Preserve the observed surviving mutant before writing its killing regression.

## Resume

Review continues on isolated copies. Parent will not change live source until that pass completes. No commit, merge or push.

## Events

### note — 2026-11-11T12:55:15Z — unknown
<!-- event {"id":"01M75ATH071FADRGJGYH9X0C5A","kind":"note","created_at_ms":1794401715207,"author":null} -->

> ONE review completed. Canonical bounded correction /var/tmp/ep11-01a15/bounded-correction-v1/final/resolution.json preserves exact M01/M03/M04 hashes; all three assertion-level replays fail as expected with syntax0/no timeouts. Expanded corrected baseline216tests/29optional skips. Real replay-substitution counterexample now specifically rejects the original survivor mutation mismatch. Preliminary wrong-mock errors are retained separately and not used for admission. Final current-source verification v3 running.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
