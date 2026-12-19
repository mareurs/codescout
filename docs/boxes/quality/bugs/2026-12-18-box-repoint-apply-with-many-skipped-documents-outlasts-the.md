---
kind: entry
status: landed
title: box repoint apply with many skipped documents outlasts the 30 s tool timeout and prints no progress
anchors:
- docs/boxes/scripts/repoint.py sha256:d183f228b8e567ab2bd536ffdb537e15d71ec19c508a49c4607f10a616ee8cb8
claimed_by: codescout:53442150-b8fe-42da-8e11-5db8672645c2
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-19 open -> taken codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 edited:claimed_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 taken -> landed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
severity: low
status_since: 2026-12-19
unverified: not reproduced on HEAD at filing; taken from the friction
---

**From friction:** 2026-12-17-box-repoint-apply-on-30-skipped-documents-outlasts-the-30-s

## Summary
`box repoint` with `apply: true` and a `skip` list of 30 paths ran past the 30 s default tool timeout and died after rewriting four of five documents. The agent cannot tell from the dead call which documents changed.

## Symptom
Second run with `timeout_secs: 300` rewrote the fifth document and printed `1 document(s), 1 citation(s)`. A rerun is safe: a rewritten citation no longer matches.

## Reproduction
`codescout box repoint '<json>'` with `apply: true` and about 30 `skip` paths on a repository with many documents. A dry run with one move took 7.4 s; apply was not re-measured. Not reproduced on HEAD at filing.

## Root cause
`--help` (text of docs/boxes/scripts/repoint.py) says nothing about duration or the 30 s tool timeout; the catalog scan prints no progress; only the apply loop prints one `rewrote` line per document.

## Evidence
Friction measured 2026-11-25, re-read 2026-12-17.

## Fix
State in the help that apply can exceed 30 s, or print a progress line per document (also during the scan).

## Tests added
In docs/boxes/scripts/tests/test_repoint.py: the apply prints `writing N document(s), M citation(s)` before its first `rewrote` line; a dry run and a run that changes nothing print no such line; the help names `timeout_secs` and says a rerun is safe.

## Resume
Fixed in 979696706. The help says apply can pass the 30 s default of `run_command` (pass `timeout_secs` 300) and that a rerun is safe; apply prints `writing N document(s), M citation(s)` before the first write. The verb already runs with PYTHONUNBUFFERED=1, so the `rewrote` lines reach a call that dies. Checked: pytest (21 passed; with the print removed the apply test fails), gate green, the real `box repoint --help` shows the text and a dry run ran. Not run: a real `apply` that dies on the timeout, so whether the caller's tool keeps the partial output of a killed call is not shown. No scan progress line was added: the scan took 7 s, and a line per N documents costs every normal run.
