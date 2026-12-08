---
kind: entry
status: wontfix
title: 'a_terminal_ctrl_c_reaches_the_script_once failed once in the LEAN lane: the script saw two SIGINTs in the first of ten trials'
closed: 2026-12-08
created: 2026-11-23
entry_kind: bug
last_observed: 2026-11-23
log:
- '2026-11-23 open created codescout:307e4c30-86c4-44d3-8d16-8f85001da61e'
- '2026-11-26 open -> zombie codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-26 edited:last_observed codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-12-08 zombie -> wontfix codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
status_since: 2026-12-08
---

**Summary:** `cli_py::a_terminal_ctrl_c_reaches_the_script_once` (`tests/cli_py.rs:741`) failed once in the LEAN lane of `./scripts/gate.sh` on 2026-11-23, and passed in the DEFAULT lane of the same run. It guards the rule that a terminal Ctrl-C reaches the script once: the runner must not forward a second SIGINT. Affects anyone who reads a red LEAN lane. Whether it is a flaky test or a regression of the fix is not established.

**Symptom:** the assertion at `tests/cli_py.rs:788` printed `SIGINTs the script saw: ["2", "1", "1", "1", "1", "1", "1", "1", "1", "1"]`. Only the first of the ten trials saw two. The test took 6.997 s in LEAN and 6.534 s in DEFAULT (pass). LEAN: `12970 tests run: 12969 passed, 1 failed`.

**Reproduction:** not reproduced. Seen once, in `./scripts/gate.sh` run on the shared checkout with `git rev-parse HEAD` = `94ef69dd72d3e34348a6f3ba61b7d31354523741` (the result line of the run, ts 2026-11-23T10:17:47+0200, seconds_total=783, in `~/.local/state/codescout/gate-pool.log`; gate.sh reads HEAD when the run ends, so a commit made during the run would show here), with other sessions running builds and gates on the same machine. The same run's DEFAULT lane passed the test.

**Root cause:** not found. Two readings the data does not separate: (1) the second SIGINT is the one the test comment describes ("the second can merge into the first while it is pending"), so the runner's rule "do not forward a signal that a terminal sent" has a window under load; (2) the first trial runs before the runner or the pty has settled, and the script's handler counted a signal the kernel sent to the foreground group plus one more. The comment of the test says that before the fix 6 of 8 trials saw two, so one trial of ten is a low rate, and it is the first trial.

**To do:** run the test in a loop under load (`scripts/with-slot.sh cargo test --test cli_py a_terminal_ctrl_c_reaches_the_script_once` a few hundred times, with a parallel build running) and record how often and in which trial index two appear. If only trial 1 ever fails, read the setup of the first trial.

## Closed

2026-12-08: not reproduced. 30 runs of the named test in a loop on the main checkout: 30 passed, 0 failed. The one earlier failure has no cause on record. Reopen with the failing output if it returns.
