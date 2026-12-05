---
id: '30fca68660938262'
kind: bug
status: fixed
title: Verified workflow tests leave cleanup, cost, identity and deadline guards unexercised
tags:
- cluster/unclassified
- agent-lifecycle
- test-coverage
closed: 2026-11-05
opened: 2026-11-05
owner: marius
severity: high
---

# BUG: Workflow failure boundaries lack mutation-sensitive tests

## Summary
Independent review applied fourteen exact mutations in private copies. Five were killed and nine survived all 26 lifecycle tests. Eight survivors remove distinct intended guards; the ninth public receipt predicate may be redundant with the unchanged lifecycle invariant and is not classified as a substantive gap without further evidence.

## Class fit
Unclassified: this is absent scenario coverage across a new composition boundary, rather than an existing assertion proved incapable of failing. A working budget-stop test leaves cleanup, pending usage and native worker identity paths unvisited.

## Symptom (Effect)
All 26 lifecycle tests pass when cleanup failure no longer invalidates completion, when known cost is discarded on cleanup failure, when unknown_provider_cost is forced false, when worker image/label mismatch or multiple workers are accepted, when the campaign-total receipt guard is removed, when verification ignores pending usage/transport errors/budget stop, or when the verifier drops its post-command deadline guard.

## Reproduction
Run python3 -B /tmp/workflow-review-20261105.py. The runner copies current research tools into /tmp, preserves source hashes, runs a clean baseline, applies each exact splice once, executes all 26 lifecycle tests, restores source, and saves logs and verdicts. Initial run completed with exit 0; baseline and all mutants ran 26 tests. It does not modify research source/index/branches and uses the local proxy fixtures only.

## Environment
Uncommitted verified-worker composition on research base f89af31e371268944b4e5e920f27a591bfe7bf75, 2026-11-05. Separate pilot suite passed 28 tests.

## Root cause
WorkflowTests has one real composition fixture covering fail-then-budget-stop, and one invalid-manifest case. It does not drive the distinct cleanup, unknown-cost, identity mismatch, ambiguous worker or elapsed public-command cases.

## Evidence
/tmp/workflow-review-20261105/mutations.json contains all fourteen exact splices, original/mutated SHA256s, verdicts and per-run log paths. source-hashes.json contains the full copied Python inventory hashes. Surviving IDs M04, M05, M06, M07, M08, M09, M10, M12, M13. M13 removes completed/passed from the final predicate and may be invariant-redundant, so the observed nine survivors are not asserted to be nine behavioral defects.

## Hypotheses tried
Actual mutation application and observed unittest results, not hypothetical coverage reasoning. No real provider calls or credential reads.

## Fix

Added discriminating tests for cleanup invalidation/cost preservation, unresolved provider usage, identity/ambiguity, campaign balance, provider-state refusal and post-command deadline. Reapplied the exact initial14 mutations after the tests.

## Tests added

Initial14 applied mutations:5 killed/9 survived,26 tests per run. Exact recheck:13 killed/1 invariant-equivalent survivor,34 tests per run. M13's public predicate is redundant with genuine PublicVerifier returning None only after completed+passed receipt; its survival is retained, not forced to fail through a mock-only fixture. Raw and durable mutation logs are linked in report0185b660ea701471.

## Workarounds
Native qualification covers successful transport but does not replace guard-specific regression tests. Do not treat the green narrow suite as proof of these boundaries.

## Resume

Defect fixed and verified in the research worktree. No further repair on this issue; integration onto experiments and the future paid calibration are separate. No push.

## Fix provenance

- **SHA:** `0998c3b64f81c13331db26e0091ff25404272c66` (`research/fixed-acceptance-population-20261101`, unmerged)
- **patch-id:** `971ae969a0c1417a98d387e1c314a1fec4dbf3b2`

Full research worktree gate passed all five lanes; current lifecycle/composition suite34 tests and actual native controls3/3 passed. Keep unarchived until integrated and verified on experiments.

## References
Plan [[2026-11-05-verified-worker-composition]]; actual functional bugs [[2026-11-05-verified-workflow-stale-terminal-understates-known-cost]] and [[2026-11-05-public-verification-does-not-pin-container-id]].
