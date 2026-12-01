---
id: f6eef24a60b8698e
kind: bug
status: wontfix
title: New external pilot controller bootstrap omits the lifecycle import directory
tags:
- cluster/unclassified
- evaluation
closed: 2026-12-01
opened: 2026-11-05
severity: low
---

# BUG: New repair preparation controller fails at import before preparing arms

## Class fit

Controller module-resolution mismatch: the reviewed lifecycle entry currently imports its sibling qualify module by a top-level name. New orchestration supplied tools and pilot directories but omitted the lifecycle directory. This differs from a model/runtime failure because Python exits before constructing an arm, reading credentials or spending anything.

## Symptom (Effect)

`/tmp/prepare-external-matched-repairs-01a15ca9-20261105.py` exited1 with `ModuleNotFoundError: No module named 'qualify'`, from tools/agent_lifecycle/external.py:11. Background @bg_000000c8. No four-arm preparation or repair started.

## Root cause

New controller bootstrap did not reuse the working source-author script's explicit lifecycle search path. The same omission exists in the newly drafted synthetic-wire and campaign controllers and must be corrected before use. Do not change the reviewed production adapter during the experiment to compensate for incorrect invocation.

## Fix

The three new controllers now reuse the working lifecycle search path and direct `import external` bootstrap. Preparation rerun @bg_000000c9 exits0 and constructs all four manifests with0 provider/credential calls. Earlier failed import @bgc8 remains preserved. No reviewed production adapter was changed. Actual synthetic CLI wire qualification is running; no paid repair launched.

## Evidence

`/tmp/codescout-bg/455879-a720241d-bg_000000c8.json` and its log. The error occurs during imports at line5, before main() and any arm mkdir. Author script `/tmp/external-author-once-01a15ca9-20261105.py` provides the known-working bootstrap.

## Tests added

Actual import failure observed before correction; corrected preparation executed successfully and validated all four arm manifests using the existing production validator. Synthetic wire/campaign execution still pending at this checkpoint.
