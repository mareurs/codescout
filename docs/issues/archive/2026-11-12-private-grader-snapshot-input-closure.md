---
id: '42491430374f235a'
kind: bug
status: wontfix
title: Frozen private grader leaves existing snapshot inputs outside the official test patch candidate-controlled
tags:
- cluster/selector-narrower-than-its-population
- effort-steering
- evaluation
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-12
owner: marius
related:
- '9acb2c379cf66505'
severity: high
unverified: Exact restoration gap reproduced with real path arguments on fixture bytes; an actual benchmark false acceptance has not been run. New cohort remains unpaid.
---

# BUG: Private restoration does not close over existing test inputs

## Summary

The frozen independent multilang live grader derives restoration paths only from record.test_patch. In Skim those are tests/options.rs and two snapshots. Other original snapshots are not restored after applying a candidate patch. Source-level verification in evaluator_entry only fixes hashes for the registered official test files; another candidate-edited snapshot is treated as candidate source. This permits the evaluator to consume candidate-controlled expected output rather than the unchanged original oracle.

## Class fit

The selector covers only hidden-patch paths, a smaller population than the original tests and fixture/snapshot inputs those tests read. Unlike the related9acb2c379cf66505 in baseline.restore_paths, this instance is the separate frozen multilang_tasks.live_grader plus tasks.RESTORE_SH path and prospective effort-protocol wrapper. It can affect expected snapshot content as well as added fixtures.

## Symptom (Effect)

New source/control qualification cannot establish that all original test assertions are independent of model edits. The three ordinary baseline/reference/repeat controls do not express this failure because their candidate patches leave unrelated oracles untouched. No new paid repair attempt is admitted.

## Reproduction

Exact frozen99file package verified before/after. Load actual Skim official test_patch path list; create an isolated Git fixture with those paths and another actual original snapshot path. Modify all fixture files as a candidate would. Run the exact frozen RESTORE_SH in an owned readonly-root container against the same official path arguments. It restores the3official files but the other existing snapshot stays candidate-controlled. No benchmark test or false acceptance is claimed by this fixture.

## Environment

2aa6 prospective research worktree; immutable private package /var/tmp/ep11-01a15/private-package/evaluator/source/tools/setup-ab-eval. Actual owned format/runtime image d6e877bb...; no network/model/provider call. Probe and complete raw inputs/results: native-feedback-preparation-20261112/skim-rs__skim-1044/test-restore-scope-probe-v1.

## Root cause

live_grader computes test_files=tasks.patch_files(record.test_patch), applies the candidate, invokes RESTORE_SH only for test_files, then applies official test_patch. RESTORE_SH loops over only its supplied paths. evaluator_entry._run_grade likewise registers fixed_test_sha256 for those official files. Thus a snapshot dependency outside that selector is neither restored nor compared against original expected bytes.

## Evidence

Actual probe exits0: all3official paths return to canonical fixture bytes and an actual original snapshot outside that set retains candidate bytes. The frozen package inventory stays exact99. Existing baseline/reference controls are not adversarial test-input controls. Raw source/live_grader and RESTORE_SH bodies were read directly; no search count stands in for behavior.

## Hypotheses tried

Not an image permission, compiler or parser failure. Skim gold production paths and official test-patch paths are disjoint, so this is independent of the separate co-located-production restoration problem. No old paid verdict has been reclassified; whether any old candidate changed an unprotected oracle requires a separate artifact audit.

## Fix

Pending a versioned prospective trusted-test-input closure: freeze standalone test/fixture/snapshot roots from original public source plus the official test patch, restore and verify those bytes independently before grading candidate production code, preserve candidate captures/costs, and retain an explicit audit for inline test changes. Do not edit the immutable99file historical package/results or silently narrow the expected label set. Test/source and private stream changes need exact control replay and independent applied review before paid admission.

## Tests added

Actual candidate-controlled-snapshot fixture above demonstrates the gap. No protection fix or actual benchmark false-acceptance test yet.

## Workarounds

Keep new paid admission closed. Retain current source/reference controls as their literal component evidence; they do not prove adversarial oracle independence. Do not exclude the task to avoid a harness defect.

## Local prospective implementation checkpoint — 2026-11-12

In2aa6, trusted_test_inputs seals canonical standalone roots with full archive/membership/hash/mode/link validation before mutation; restore replaces only those roots, and a separate read-only post-grade verifier rejects changed or added input. feedback_trusted_inputs copies sealed artifacts plus a hash-checked helper into an immutable owned container and executes it with isolated Python. evaluator_entry optionally installs this at the actual control.rebuild boundary after candidate/official setup, filters those roots from candidate-production checks, verifies before container removal and restores the original backend functions in finally. The historical99file package is unchanged.

Observed counterfactual: actually disabling the rebuild hook leaves all10old evaluator tests green. Only after observing that survivor, a new consuming regression was added; it fails with the same hook mutant because rebuild sees candidate oracle bytes, and passes with the hook restored. New transport5tests and core11tests pass; full effort suite532tests/OK with68explicit runtime skips. Actual V4 synthetic Docker control on Arrow private image verifies restored oracle/official new test, deleted candidate-added test, unchanged candidate production and later tamper rejection without restoration, with owned cleanup. Raw V1/V2 permission-invalid controls remain preserved(known5f61da17fabfaa11).

Not complete: public-role root inventories for all4tasks, mandatory prospective admission/config bindings, inline/otherwise-unprotected assertion audit, original-JUnit stream qualification, exact benchmark baseline/reference/repeat replays, final gate and independent applied-mutation review. No actual benchmark false acceptance or old verdict reclassification is claimed; no new paid provider call.

## Actual protected benchmark controls — 2026-11-12
**Arrow protected component terminal:** V5keeps the same original labels/assertions/prepared commands/image/public/reference as V4 and adds the9public-role roots,706entries/671files. Actual baseline is valid compile_failure with0parsed statuses and3968missing because compilation stops; gold/reference-repeat each pass all3968selected with0missing(3992totalparsedkeys). All706canonicalentries are verified after each grade, with2actualcgroup probes/noOOM,3distinctcontainers/freshabsence. [Reopened audit](../trackers/effort-steering/evidence/native-feedback-preparation-20261112/arrow-private-v5-control-audit.json) verifies99frozenpackagefiles/18privatebindings unchanged. Audit-script KeyError on a nextest-onlyfield was corrected after reading actual libtest keys; failed log retained(F-30). Skim component below stays valid. Mandatory all-task admission, other2inventories and blinded inline assertion audit remain open; no earlier outcome is reclassified.

Skim's three actual original588-label controls meet expectations with the optional canonical-input wrapper active: baseline valid test_failure with only originalF2P failing, gold/repeat each588/588pass, all0missing. For each of three distinct containers, the actual installer restores553canonical entries before rebuild and the read-only post-grade verifier confirms the same entries afterward. Runtime/actualrunner version/fresh cleanup pass. Control audit reopens99frozen package files and18private bindings unchanged. This complements the actual synthetic tamper control and observed consuming-hook mutant; it is not an actual benchmark false-acceptance reproduction or closure of legacy unprotected graders. Mandatory all-task admission, other repositories, inline assertion scope and final review/gate remain pending.

## Resume

Add an observed failing protection regression, implement a minimal generic wrapper/source contract, reapply the counterfactual with the protection removed and observe the test, replay exact private controls, and bind the corrected source in sixteen-slot qualification. Keep prospective changes separate from closed pilot history.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
