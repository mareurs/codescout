---
id: '1f1566adf77acfc0'
kind: bug
status: mitigated
title: Isolated private entry cannot import newly added host helpers
tags:
- cluster/unclassified
- effort-steering
- evaluation
topic: effort-steering
closed: 2026-11-12
no_fix_commit: Prospective isolated research WIP only; source custody preserved, publication withheld.
opened: 2026-11-12
owner: marius
related:
- '42491430374f235a'
severity: high
unverified: CLEARED 2026-11-12 actual isolated worker load and all3original588-label Skim private controls pass expected outcomes, including both new helper branches. Exact source/input/runtime bindings and99file package reopened unchanged. Remaining whole-cohort/gate/review work is tracked in plane3611c15626226fb.
---

# BUG: Isolated private evaluator cannot resolve its sibling helpers

## Summary

The private controller launches evaluator_entry.py with Python -I. New optional trusted-input and nextest branches import sibling host helper modules, but isolated Python omits the script directory from its search path. Unit discovery normally puts that directory on sys.path and hides the integration failure.

## Class fit

Unclassified runtime/bootstrap contract mismatch: successful in-process imports rely on an ambient search path that the actual isolated worker intentionally removes. This is distinct from a missing installed dependency: the helper source exists next to the entry, but is unreachable under the launched import contract.

## Symptom (Effect)

Actual isolated-subprocess regression: ModuleNotFoundError: No module named trusted_test_inputs. Fourteen evaluator tests run, one fails. Thirteen earlier tests passed because none executes the helper lookup after a true -I loader bootstrap.

## Reproduction

In2aa6, test_isolated_entry_load_exposes_only_its_validated_host_helper_directory constructs exactly99physical stub package files and a valid acceptance/command config. A real python3 -I -B subprocess loads the actual evaluator_entry, calls its _load, then imports trusted_test_inputs from the entry directory. It fails on the current source. Raw isolated-helper-bootstrap-red.log is retained.

## Environment

Linux Python3.14, prospective2aa6 WIP. The real run_arrow_private_controls_v4 controller also uses -I -B. No actual benchmark grade or provider call was needed to expose the seam.

## Root cause

Evaluator _load prepends only the frozen99file package to sys.path. Its new sibling-helper imports therefore work under unittest discovery and fail in the isolated worker. Measured2026-11-12 by the actual subprocess above; the failure is not inferred from a search hit.

## Evidence

Raw RED:14tests,1failure, isolated subprocess returncode1 and ModuleNotFoundError. The private clean Skim image/readback is independent of this host-side failure and is retained.

## Hypotheses tried

Installing another package is unnecessary: the required source files already exist. Removing isolation would weaken the existing contract. Instead expose only the entry's physical reviewed helper directory after binding checks, and require explicit hashes for helpers needed by the active new branch.

## Fix

Local _load now exposes only the entry's physical source directory after binding validation, then prepends the verified frozen package so it retains first precedence. Active trusted-input branches require explicit trusted_test_inputs.py/feedback_trusted_inputs.py hashes; host-only nextest additionally requires feedback_nextest.py. Symlinked, missing or changed helper bindings fail before loading the new branch. Frozen99files and global Python configuration are unchanged.

## Tests added

Observed isolated-subprocess RED becomes GREEN. The same regression rejects an active trusted-input branch missing the required transport helper binding, then accepts explicit correct bindings. Full effort suite542tests/OK with68explicit runtime skips. Actual Skim private config also passes a real -I -B _load preflight: sys.flags.isolated=1, config SHA30ab12c2c5e57f3375abb6bfc1fe0e262105e86aeaaf949087c0c1b1ce1d1b10 and entry SHA85e3cd24158f154366f7e01f50f4afa7441f0e00f2a357c30331f1114d52ae37. This qualifies host loading, not benchmark grades.

## Workarounds

Paid admission remains closed. Do not rely on in-process helper tests as evidence about the isolated worker.

## Resume

All3actual original588-label Skim controls now terminate with expected baseline-negative/reference-positive/repeat-positive outcomes, complete canonical input/runtime proof and fresh cleanup. The new helper imports work through the actual -I worker, not only unittest. Continue whole-cohort qualification/gate/review in plane3611c15626226fb; publication remains withheld.
