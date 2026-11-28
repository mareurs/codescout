---
kind: entry
status: fixed
title: a cli::boxes::run_verb test failed twice in about 30 runs, probably Text file busy after a stub script is written and executed in a multi-threaded test process
closed: 2026-11-28
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

## Summary
Two of about 30 runs of `scripts/with-slot.sh cargo test -p codescout --lib -- boxes:: librarian::tools::delete` had one `cli::boxes::run_verb` test fail. Both were the first run after a compile. The panic text was not captured, and the failure did not come back in more than 30 later runs, also not under CPU load. The cause is a suspicion from reading the code, not a measurement.

## Symptom (Effect)
One `cli::boxes::run_verb::tests::*` test failed per affected run. Not recorded which one, or with what text. Suspected text: `cannot run <stub.sh>` (the verb runner's mapping of an exec error) with `Text file busy (os error 26)`; this was NOT observed.

## Reproduction
Not reproduced. Seen by the implementer of the branch that fixed bug `768aba4b6416840c` (2 of about 30 runs), then not in more than 30 further runs.

## Environment
Linux, git 2.56.1, `experiments` around `350d4cf6e`, 2026-11-20, `scripts/with-slot.sh` with a `TMPDIR` under `/dev/shm`.

## Root cause
Unverified. Read by the reviewer of that branch: `stub()` in `src/cli/boxes/run_verb.rs` (about lines 333-351) writes `stub.sh` with `std::fs::write` (the fd is closed on return), calls `set_permissions(0o755)`, and the test then executes it through `run_verb` (`Command::new(exe).status()`, about lines 161-173). `chan.sh` (about 464-471) and `forge.sh` (about 493-500) follow the same write-then-exec pattern. The classic race: another test thread forks while this thread has the script open for writing; the child inherits the write fd until its own exec; an exec of the script in that window fails with `ETXTBSY` (os error 26). Only the tests named in the review were read: `before_holds_the_files_in_subfolders_too` (about 482-488) and `a_failing_verb_that_created_files_prints_through_run_and_commit` (about 691-697).

## Evidence
- The implementer's report: two failing runs of about 30, first run after a compile, panic text not captured.
- The reviewer's reading of `run_verb.rs` (lines above). The commit that fixed `768aba4b6416840c` adds no child process to these tests.

## Hypotheses tried
Loop run, 2026-11-20: 25 runs of `scripts/with-slot.sh cargo test -p codescout --lib -- cli::boxes::run_verb --test-threads=16`. A forced recompile (`touch src/cli/boxes/run_verb.rs`) preceded runs 1, 6, 11, 16 and 21. Result: 25 of 25 exit 0, no panic text. This does not confirm or reject the `ETXTBSY` suspicion: the race did not occur in 25 runs, and the earlier two failures stay unexplained. Total without a reproduction: more than 55 runs.

## Fix
None yet. If the race is real, a way out is to write the script and keep no writable fd open across a fork (for example write to a temporary name and `rename`, or serialize the tests that fork while a script is open), but that is not decided and not tested.

## Tests added
N/A: not fixed.

## Workarounds
Re-run the one failing test. Treat a single first-run failure of a `run_verb` test as unproven until it repeats.

## Reproduced 2026-11-26

HEAD `8835b631c`, reproduction subagent: `scripts/with-slot.sh cargo test -p codescout --lib cli::boxes::run_verb -- --test-threads=32` ran clean 60 times, then failed once in 40 runs with 8 background fork loops: `a_root_verb_runs_through_py_with_the_project_and_no_box_variables` panicked at `src/cli/boxes/run_verb.rs:995:77`: `Text file busy (os error 26)`. This confirms the ETXTBSY hypothesis. nextest cannot show it: it runs one process per test.

## Resume
Catch it: run the `cli::boxes::run_verb` tests in a loop after a forced recompile (`touch src/cli/boxes/run_verb.rs`) with output kept (`2>&1 | tee`), or run them with `--test-threads=16` in a loop, and keep the first panic text. If the text is `Text file busy (os error 26)`, the hypothesis holds; then choose the fix above. If it is another text, record it and drop this hypothesis.

## Another occurrence
2026-11-23, E6a Task 4 (feat/e6a-derived-writes-20261123 at 54703e85b): `cli::boxes::run_verb::tests::a_root_verb_runs_through_py_with_the_project_and_no_box_variables` failed once with ETXTBSY in a parallel `cargo test --lib` run, and passed on the re-run. The text was `Text file busy`, so the hypothesis above holds for this test as well.

## References
- `src/cli/boxes/run_verb.rs` (`stub()`, the tests named above)
- Bug `768aba4b6416840c` (archived), whose fix branch saw the failures

## Closed

Fixed in ea671d6c8 (patch-id cfc6d77fd409) on experiments, reviewed by an Opus reviewer and green in the gate: Verified the defect: launch() in src/cli/boxes/run_verb.rs spawned the stub once and failed on ETXTBSY, and the bug entry records the panic at run_verb.rs:995:77. Added spawn_when_not_busy(), which retries Command::spawn up to 50 times, 20 ms apart, while the error kind is ExecutableFileBusy. After 
