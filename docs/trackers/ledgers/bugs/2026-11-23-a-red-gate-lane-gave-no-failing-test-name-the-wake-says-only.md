---
kind: entry
status: fixed
title: 'A red gate lane gave no failing test name: the wake says only exited N, and the tail of the run holds only the summary'
closed: 2026-11-23
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:5cd5b3bc-8eae-4e42-adf6-367e3ec61946'
- '2026-11-23 open -> fixed codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
status_since: 2026-11-23
unverified: the failing tests of the run of 2026-11-23 were not seen; the pool log holds exit codes only
---

**Summary:** gate.sh read none of its lane output, so a red LEAN or DEFAULT lane reached the session as an exit code with no test name.

**Symptom:** the wake of a background gate said LEAN=101 and DEFAULT=100 and nothing about what failed. A rerun of the lean chain was green (12992 passed), so the cause was not visible from the exits.

**Reproduction:** run ./scripts/gate.sh in the background with a failing test. The wake text is `exited N after T. Read it with run_command("tail -50 @bg_N")`. The nextest FAIL lines come before the doctest lanes, the Python lane output and the summary lines, so they are above the last 50 lines.

**Root cause:** wakeMessage in codescout-companion hooks/wake-on-job-end.mjs carries only the exit code of the job record. scripts/gate.sh said it does not read lane output.

## Fix provenance

- **SHA:** b5415a8c1 (experiments)
- **patch-id:** 0ea4c9065f90ac93db5e4faeb878a5db324e57f5

**Fix:** gate_lane keeps each test lane output in a file, and gate_failure_digest prints a GATE FAILURES block before GATE SECONDS (case AB of tests/gate-slot.sh). Related, found by name only because someone read the output: the three open bugs on a test that failed once in the LEAN lane (a_terminal_ctrl_c_reaches_the_script_once, adversarial_query_shapes, cli::boxes::run_verb). The cause of the LEAN=101 and DEFAULT=100 run of 2026-11-23 is not established.

## Closed

Fix b5415a8c1 (patch-id 0ea4c9065f90ac93db5e4faeb878a5db324e57f5) is on experiments. I ran tests/gate-slot.sh on 2026-11-23: 629 passed, 0 failed, with AB1 to AB4 (12 assertions) green: one GATE FAILURES block, before GATE EXITS, inside the last 50 lines, naming a FAIL, a TIMEOUT, a build error and a failing doctest, and nothing for a green run. What this proves: gate.sh prints the names for lane output shaped like nextest's. What it does not prove: the patterns against a real red run. The first real red gate confirms or refutes it. The cause of the LEAN=101 and DEFAULT=100 run of 2026-11-23 stays unexplained and is tracked by the three bugs on a test that failed once in the lean lane.
