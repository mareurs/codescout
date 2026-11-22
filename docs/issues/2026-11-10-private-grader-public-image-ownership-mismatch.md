---
id: '5f61da17fabfaa11'
kind: bug
status: mitigated
title: Private grader cannot apply patches in non-root public derivative images
tags:
- cluster/unclassified
- effort-steering
- evaluation
closed: 2026-11-12
no_fix_commit: Image-scoped experiment workaround only; frozen grader source is unchanged, local source remains archived WIP under withheld publication.
opened: 2026-11-10
severity: high
unverified: All three actual Arrow controls and final-image public/readback checks pass. Remaining work is complete four-task and actor-context qualification, gate and independent review.
---

# BUG: Public derivative image ownership prevents private grading setup

## Summary

The frozen public task images deliberately use UID/GID1000:1000 for immutable observations. Existing live_grader instead expects to restore and patch /testbed in place. The first fixed-pair diagnostic produced six setup-invalid controls, not functional model/reference failures.

## Class fit

Unclassified: public observation images and the independent private evaluator have different write-ownership requirements. This differs from disk exhaustion or compiler crashes: execution stops at Git restore/apply before any rebuild or test command.

## Reproduction

Run the registered base/reference/reference-repeat controls for Lean1168 and Obscura421 with live_grader(capture_streams=True) and their frozen derivative images. Base controls stop at fatal dubious ownership in /testbed. Reference and repeat controls stop at unable to unlink/write reference production files: Permission denied.

## Root cause

Both actual image Config.User values are1000:1000. live_grader creates the container without an explicit evaluator user or writable source preparation, applies the candidate and then restores private-test files in /testbed. Actor-observation readiness did not establish this separate evaluator setup contract. Actual /testbed owner/mode and a safe evaluator correction are being checked; do not infer that root alone suffices.

## Evidence

[Diagnostic preregistration](../trackers/effort-steering/evidence/fixed-oracle-diagnostic-20261110/registration.json). Host-only grader ledger fixed-oracle-diagnostic-v1 has both results.json files, complete errors, before/final inspect and cgroup snapshots. All six returned container_removed:true and steps:[]; no compiler/test status was observed. No model/provider call. Frozen tasks, expected populations and prior registrations remain unchanged.

## Corrected diagnostic terminal — 2026-11-10

All6V2controls completed with no setup error, unchanged preregistered grader source, full expected-status populations and fresh container absence. Explicit private UID0 resolves the observed restore/apply ownership failure in these controls. Source integration/runtime admission remain open; separate selected-test network, init-reaping and LeanF2P contract defects prevent paid admission. [Final report](../trackers/effort-steering/reports/2026-11-10-fixed-oracle-diagnostic.md).

## Arrow new derivative recurrence — 2026-11-12

Known recurrence at a new image boundary: common-v3 final public COPY explicitly assigns1000:1000 and the independent grader still supplies its registered private0:0 user. Baseline control in private-preparation-v3 stops before any rebuild/test step with Git fatal detected dubious ownership in /testbed; raw steps[], complete removal, valid:false/measurement_invalid. Reference/repeat were not started after that first invalid control. Unlike the earlier two fixed-pair images, explicit private root alone is insufficient here. Original invalid request/config/verdict/source remain unchanged. Inspecting physical /testbed and .git owners before a narrowly scoped derived-image correction; no host-global safe.directory/config change or new model call.

## Arrow ownership component correction — 2026-11-12

Actual isolated probe confirms /testbed and .git both1000:1000 mode755 under common-v3 and the registered private UID0 cannot read Git HEAD with Git ownership protection. A separately derived image chowns only its /testbed tree to0:0; no host/global Git configuration or frozen grader source is changed. Image5248bed949d8764c1cc6015676142746148f5bf69074bbe38cc84f6c8806411f passes build-time Git HEAD/owner probes. Actual UID1000full public readback checks1361file/link entries with0differences, cleanup complete. New private-v4 baseline gets through setup/rebuild/print and returns valid:true,pass:false,compile_failure(45.0455s), with the original expected labels retained and complete runtime/cleanup proof. This is the intended baseline-negative control, not3968observed test failures: compilation prevents statuses. Gold reference/repeat still running; all-three acceptance and final runtime admission are not claimed. V3 invalid control and V2 preparation path-collision evidence are retained.

## Arrow private terminal — 2026-11-12

All3new private-v4 controls meet the frozen expectations on the same final image5248bed9...: baseline valid compile_failure/pass:false(45.0455s); gold reference valid pass:true(200.7132s); independently repeated gold reference valid pass:true(200.4021s). Both positives have0missing selected statuses; all3968originalselected names and assertions are unchanged. No provider/client-model call. Both exact public scopes also pass separately on baseline and reference on this final image. UID1000full source readback1361file/link entries has0differences; no host/global configuration changed. Control/runtime/source bind census will be reopened for final admission; this terminal does not qualify the other three tasks or prove efficacy.

## Trusted-input container controls — 2026-11-12

The first synthetic trusted-input transport control used Skim public image d6e877bb... and stopped at unlinking /testbed/tests. A separate actual read-only ownership probe reports /testbed, tests and snapshots as1000:1000 mode755, with write:false for the registered private0:0/cap-dropALL profile. This is another known public/private ownership boundary; it is not a model or benchmark failure. V1 owned cleanup is true. A second fixture on the Arrow private image also failed after host docker-cp of the candidate directory; its fixture metadata composition remains unqualified, and no benchmark conclusion follows. Both failures and their exact producers/results remain unchanged.

Versioned V3/V4 synthetic controls create candidate fixture bytes inside the owned Arrow private container, matching the real grader's root patch application. Actual setup records directories0:0 mode755, file0:0 mode644. Both controls restore canonical inputs, preserve candidate production, remove candidate-added tests, retain official new tests, and reject later oracle tampering without restoring it; owned cleanup and no provider call are confirmed. V4 checks the current isolated-Python transport source. Skim's actual private clean/ownership image and all-task control replay remain pending; these synthetic controls do not qualify them.

## Fix

A bounded diagnostic correction is registered, not yet qualified: private-evaluator-diagnostic-v2 explicitly supplies --user0:0 and --memory-swap8g to the existing4CPU/8GiB live grader. The actor/public observation profiles are unchanged. Actual Lean probe observed /testbed and .git0:0 mode755, production file0:0 mode644; UID0 can read Git HEAD and has write access with all capabilities dropped. No image/global permission or Git configuration changed. [V2 registration](../trackers/effort-steering/evidence/fixed-oracle-diagnostic-v2-20261110/registration.json) predates both corrected control jobs. V1's six invalid attempts are retained. Root ownership alone does not prove complete private controls; outcomes remain pending.

## Tests added

No production fix claimed. Existing six actual controls are negative setup evidence. The correction needs an actual setup positive control and independent source/runtime binding.

## Resume

Inspect actual ownership and prove Git restore plus reference/test patch application on an isolated disposable container. Register any corrected evaluator profile before repeating diagnostic controls; retain all six invalid attempts and keep paid_ready false.
