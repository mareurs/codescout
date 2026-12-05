---
id: aa79e4013575950a
kind: bug
status: fixed
title: Invalid workflow manifest regression test touches durable attempt root when its guard regresses
tags:
- cluster/unclassified
- agent-lifecycle
- test-isolation
closed: 2026-11-05
opened: 2026-11-05
owner: marius
severity: low
---

# BUG: Invalid workflow test uses durable attempt root under regression

## Summary
The invalid-manifest test mocks TOKEN only. When early manifest validation is removed by a mutation, worker.one uses its default durable L directory before reaching the credential guard, creating launch-v1/unused and a temporary actor.

## Class fit
Unclassified: this is missing test environment isolation under the very regression the test is supposed to catch. The normal green path has no writes, so the damage appears only after mutation or real validation breakage.

## Symptom (Effect)
M11 correctly fails at Forbidden TOKEN.stat(), but leaves /home/marius/.cache/codescout-resident/codescout/hint-authority-effort-20261104/launch-v1/unused. Subsequent reapplications could fail at directory creation instead, masking whether credential validation was actually reached.

## Reproduction
Private-copy mutation M11 in /tmp/workflow-review-20261105/mutations.json replaces worker.one early workflow_adapter.validate_config(workflow) with pass, then runs the 26-test suite. Log M11_skip_manifest_before_credentials.log shows the credential guard reached. The test method patches no output paths, so normal setup writes happen before that failure.

## Environment
Research verified-worker branch base f89af31e371268944b4e5e920f27a591bfe7bf75. No actual credential read: Forbidden raises before stat. No CLI launched and no provider requests.

## Root cause
WorkflowTests.test_invalid_manifest_blocks_before_any_credential_access assumes validation remains early and does not redirect worker.L/P or stub setup, even though its purpose is to detect that assumption failing.

## Evidence
Observed M11 failure at run.py TOKEN.stat and durable unused attempt directory, with actor.json and without launch.json/receipt.json. Raw mutation log retained.

## Hypotheses tried
Verified actual side effect after mutation, not inferred from test source alone.

## Fix

The invalid-manifest regression now scopes worker.L/P to TemporaryDirectory and substitutes native_argv, retaining the Forbidden credential guard. The accidentally created launch-v1/unused was moved intact to /tmp/workflow-review-20261105/escaped-unused-attempt, and the original actor is preserved. No old receipt/source was rewritten.

## Tests added

Exact M11 reapplication now reaches the intended credential guard using isolated temporary paths and is killed. Full34-test suite passes. No real credential read, CLI launch or paid provider request occurred in the original escaped setup.

## Workarounds
Private mutation harness should patch L/P to a temporary fixture even when the test under review omits it.

## Resume

Defect fixed and verified in the research worktree. No further repair on this issue; integration onto experiments and the future paid calibration are separate. No push.

## Fix provenance

- **SHA:** `0998c3b64f81c13331db26e0091ff25404272c66` (`research/fixed-acceptance-population-20261101`, unmerged)
- **patch-id:** `971ae969a0c1417a98d387e1c314a1fec4dbf3b2`

Full research worktree gate passed all five lanes; current lifecycle/composition suite34 tests and actual native controls3/3 passed. Keep unarchived until integrated and verified on experiments.

## References
Coverage issue [[2026-11-05-verified-workflow-guard-mutations-survive-tests]].
