---
id: e6b99f20243e4fd0
kind: bug
status: wontfix
title: External native swap admission guard has no lifecycle regression coverage
tags:
- cluster/unclassified
closed: 2026-12-08
opened: 2026-11-06
owner: marius
severity: medium
---

# BUG: External native swap admission guard has no lifecycle regression coverage

## Summary
The changed 32 GiB optional swap limit has no regression coverage in the lifecycle suite. Disabling its production guard leaves all 75 tests passing.

## Class fit
Unclassified test-coverage defect: an optional Docker resource admission guard can be removed without the lifecycle suite detecting it. This instance specifically concerns the new external 32 GiB swap contract.

## Symptom (Effect)
Mutation of external.validate_prepared from `if options.get("--memory-swap", ["32g"]) != ["32g"]:` to `if False:` returned exit 0 with `Ran 75 tests` and `OK`.

## Reproduction
Copy tools from /tmp/codescout-tmp-exec-01a15ca9 (branch fix/external-tmp-exec-20261106, uncommitted diff above c1d51c446) to an isolated directory. Replace only the swap guard in tools/agent_lifecycle/external.py with `if False:`. Run `PYTHONPATH=<copy>/tools/agent_lifecycle python3 -m unittest discover -s <copy>/tools/agent_lifecycle -p 'test_*.py'`.

## Environment
Linux; Python unittest; review copy /tmp/codescout-tmp-exec-review-20261106. No active campaign or implementation source mutated.

## Root cause
The fixture omits --memory-swap and no lifecycle case adds it, so the optional-swap guard can disappear undetected. Measured 2026-11-06 with an applied source mutation through edit_code and full 75-test lifecycle discovery.

## Evidence
Baseline: `Ran 75 tests in 9.711s`, `OK`. Disabled-swap-guard mutation: `Ran 75 tests in 10.367s`, `OK`, exit 0. Control mutations to builder exec and duplicate-/tmp guard failed 4 and 1 assertions respectively. All production symbols in the review copy were restored after mutation.


After adding test_external_swap_cap_matches_32_gib_memory, reapplying the identical disabled-swap-guard mutation produced `Ran 76 tests in 10.175s`, `FAILED (failures=3)`, exit 1. Failures were the rejected 24g, 64g, and -1 subtests. Restoring production guard returned `Ran 76 tests in 9.571s`, `OK`, exit 0.

## Hypotheses tried
1. Swap contract is pinned by existing tests: rejected by observed surviving mutation.

## Fix
Add admission cases for absent swap, accepted 32g, and rejected 24g or other values, then reapply the same mutation and observe failure. No production guard change required.

## Tests added

tools/agent_lifecycle/test_external_entry.py:test_external_swap_cap_matches_32_gib_memory, added by parent implementer. Accepts absent/split32g/equals32g and rejects24g/64g/unlimited. Same observed mutation now killed; final full gate remains parent-owned.

## Workarounds
Keep the existing guard intact.

## Resume

Parent implementer to finish required gate and record fix provenance; the previously surviving swap mutation is now observed killed in the updated 76-test lifecycle suite.

## References
Main design docs/superpowers/specs/2026-11-06-executable-native-tmp-design.md; production tools/agent_lifecycle/external.py:78.

## Parent regression guard

Added ExternalEntryTests.test_external_swap_cap_matches_32_gib_memory, checking omitted/split32g/equals32g admitted and24g/64g/unlimited rejected. Reviewer reapplied the exact previously surviving production mutation after copying this test into its isolated copy: observed3subtestfailures in76tests, then restored source and observed76pass. Parent independently ran76lifecycle tests green. Production guard unchanged; test-only fix. Finalgate/commit pending.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
