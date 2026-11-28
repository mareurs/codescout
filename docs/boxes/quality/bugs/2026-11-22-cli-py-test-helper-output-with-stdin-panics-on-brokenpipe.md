---
kind: entry
status: fixed
title: cli_py test helper output_with_stdin panics on BrokenPipe when the child refuses and exits before its stdin is written
closed: 2026-11-28
created: 2026-11-22
entry_kind: bug
last_observed: 2026-11-20
log:
- '2026-11-22 zombie created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-28 zombie -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: low
status_since: 2026-11-28
unverified: Cause read from the helper's code, not demonstrated; one failure, 300 of 300 idle passes.
---

## Summary

In one full gate run the DEFAULT lane failed `codescout::cli_py a_dangling_state_link_exits_70_naming_it` (1 of 11958 tests). The panic was `called Result::unwrap() on an Err value: Os { code: 32, kind: BrokenPipe, message: "Broken pipe" }` at `tests/cli_py.rs:103`, inside the helper `output_with_stdin`, not in an assertion of the test. The test passed 300 of 300 times in a stress run on an idle machine. The cause is read from the code, not measured.

## Symptom (Effect)

The DEFAULT lane exits 100 with one failed test whose message names an I/O error and no assertion. The test took 0.124 s. The same test passed in every other run.

## Reproduction

Not reproduced. `scripts/with-slot.sh cargo nextest run --test cli_py --stress-count 300 -E 'test(a_dangling_state_link_exits_70_naming_it)'` passed 300 of 300 (about 27 ms each, sequential, idle machine, 2026-11-20). The failing run was `./scripts/gate.sh` on `31f141181` (the landed head of a change that touches only `src/librarian/`), with the Python lane and the Rust lanes running at the same time.

## Environment

2026-11-20, linux. Gate lane times of the failing run: TOTAL 582 s, PYTHON 225 s, CLIPPY 162 s, LEAN 200 s, DEFAULT 215 s.

## Root cause

Not confirmed. By reading `tests/cli_py.rs`: `output_with_stdin` (near line 91) spawns the command with a piped stdin, then calls `write_all(input.as_bytes()).unwrap()` on that pipe, then `wait_with_output()`. The failing test points `XDG_STATE_HOME` at a dangling symlink and expects `codescout py -` to refuse it, exit 70 and print `points to nothing` without running the script. A child that refuses at startup may exit, and close its end of the pipe, before the parent's `write_all` runs. The write then fails with `EPIPE` (code 32) and the `unwrap` panics. Whether the parent or the child wins depends on scheduling, which is why a loaded host can lose it while an idle one does not. Other callers of `output_with_stdin` were not checked.

## Evidence

The panic text above, read from the gate's log on 2026-11-20 (`thread 'a_dangling_state_link_exits_70_naming_it' panicked at tests/cli_py.rs:103:10`). The stress result above. The helper and the test were read in full.

## Hypotheses tried

- The `doc` error-text change caused it: not supported. The test never reads `doc` text, the failure is an I/O error in the helper, and the same change passed the gate on its pre-rebase head `d8bfad5bb`.
- The scheduling race above: consistent with the code, not demonstrated. A stress run under artificial CPU load, or a child that exits before its stdin is read, would test it.

## Fix

None. Candidate: in `output_with_stdin`, treat `ErrorKind::BrokenPipe` from the stdin write as a normal outcome (the child chose not to read), and let the test's own assertions judge the result.

## Tests added

N/A: the defect is not confirmed. A fix needs a test that makes the child exit first, for example a command that exits at once, and asserts that the helper returns its output.

## Workarounds

Rerun the lane. It passed.

## Resume

If it recurs, keep the whole `stderr` block of the failing test. Then run the stress command above while the machine is loaded (for example next to `scripts/gate.sh`) to see whether the failure appears, and list the other callers of `output_with_stdin` that expect a refusal.

## References

- `tests/cli_py.rs`: `output_with_stdin`, `a_dangling_state_link_exits_70_naming_it`.

## Closed

Fixed in e905f5f3d (patch-id ac72e6a735d2) on experiments, reviewed by an Opus reviewer and green in the gate: Fixed output_with_stdin in tests/cli_py.rs. It now accepts an ErrorKind::BrokenPipe from the stdin write, because the child chose not to read. Any other write error still panics. The new test passed after the fix, and the full cli_py test binary passed (91 tests).
