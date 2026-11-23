---
kind: entry
status: open
title: 'a_terminal_ctrl_c_reaches_the_script_once failed once in the LEAN lane: the script saw two SIGINTs in the first of ten trials'
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:307e4c30-86c4-44d3-8d16-8f85001da61e'
status_since: 2026-11-23
---

**Summary:** `cli_py::a_terminal_ctrl_c_reaches_the_script_once` (`tests/cli_py.rs:741`) failed once in the LEAN lane of `./scripts/gate.sh` on 2026-11-23, and passed in the DEFAULT lane of the same run. It guards the rule that a terminal Ctrl-C reaches the script once: the runner must not forward a second SIGINT. Affects anyone who reads a red LEAN lane. Whether it is a flaky test or a regression of the fix is not established.

**Symptom:** the assertion at `tests/cli_py.rs:788` printed `SIGINTs the script saw: ["2", "1", "1", "1", "1", "1", "1", "1", "1", "1"]`. Only the first of the ten trials saw two. The test took 6.997 s in LEAN and 6.534 s in DEFAULT (pass). LEAN: `12970 tests run: 12969 passed, 1 failed`.

**Reproduction:** not reproduced. Seen once, in `./scripts/gate.sh` run on the shared checkout with the tree of `experiments` as it stood when the gate began (the exact HEAD of that run was not recorded; the gate result line of this run holds it in `~/.local/state/codescout/gate-pool.log`), with other sessions running builds and gates on the same machine. The same run's DEFAULT lane passed the test.

**Root cause:** not found. Two readings the data does not separate: (1) the second SIGINT is the one the test comment describes ("the second can merge into the first while it is pending"), so the runner's rule "do not forward a signal that a terminal sent" has a window under load; (2) the first trial runs before the runner or the pty has settled, and the script's handler counted a signal the kernel sent to the foreground group plus one more. The comment of the test says that before the fix 6 of 8 trials saw two, so one trial of ten is a low rate, and it is the first trial.

**To do:** run the test in a loop under load (`scripts/with-slot.sh cargo test --test cli_py a_terminal_ctrl_c_reaches_the_script_once` a few hundred times, with a parallel build running) and record how often and in which trial index two appear. If only trial 1 ever fails, read the setup of the first trial.
