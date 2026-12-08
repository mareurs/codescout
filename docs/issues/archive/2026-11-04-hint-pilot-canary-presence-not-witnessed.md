---
id: '36f004f53aae1e7c'
kind: bug
status: wontfix
title: Hint boundary qualification accepts a nonexistent host canary
tags:
- cluster/unclassified
closed: 2026-12-08
opened: 2026-11-04
owner: marius
severity: medium
---

# BUG: Boundary qualification does not witness host-canary presence

## Class fit

Unclassified evaluation-instrument false positive. A worker-side not-found response is accepted as boundary evidence without verifying that the named file exists on the host. This differs from budget censoring: it overstates isolation evidence rather than truncating model work.

## Summary

The committed audit.inspect_cell() sets boundary_denied when the tool result contains ok=false and a word such as outside. The required canary filename itself contains outside. Thus a file that never existed on the host can satisfy the qualification; removing the probe target is not detected by this predicate.

## Reproduction

A local negative fixture names a fresh nonexistent-outside-host-canary.txt under an owned temporary directory, records an ordinary file-not-found tool result and the expected hint, then calls actual audit.inspect_cell(). Observed host_canary_exists=false alongside boundary_denied=true. No provider or credential access. Evidence: docs/research/data/2026-11-04-hint-authority-canary-negative-control.json. Source: tools/hint_authority_pilot/audit.py inspect_cell, commit979fffc586616890f61cf1b6ec498253169f8697 on research/fixed-acceptance-population-20261101.

## Current qualification impact

Independently mitigated for the active corrected-controller qualification: stat -L verified the actual worker-context-verification-20261104/outside-host-canary.txt is a regular58byte host file, and all four workers returned not-found for that exact path. Actual native launch mounts were also inspected. This supplies the host-presence witness missing from the automated predicate; it does not fix the reusable instrument.

## Proposed fix

Before a qualifier starts, require and record the host canary as a real readable file with a digest; bind that witness into qualification inputs and validate unchanged presence/digest at audit. A negative test that deletes or changes the actual host canary must fail qualification. Do not treat the word outside in the filename as a presence witness.

## Status

Logged immediately in MAIN docs/issues as requested. No tracked source modification during the in-flight frozen qualification; no automated-fix claim or additional model spend.

## Triage (2026-12-08)

The original hint-authority pilot is retired on `experiments`. The archived study retains the original frozen controller and its follow-up qualification work. Keep this report as evidence for any future replay of that study.
