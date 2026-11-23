---
kind: entry
status: open
title: 'cli_box a_ctrl_c_to_the_whole_group_lets_the_verb_end_and_its_cleanup_line_reaches_the_caller failed once in the DEFAULT lane: the box exited 130, not 3'
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
status_since: 2026-11-23
---

**Summary:** `cli_box::a_ctrl_c_to_the_whole_group_lets_the_verb_end_and_its_cleanup_line_reaches_the_caller` (`tests/cli_box.rs:1553`) failed once in the DEFAULT lane of `./scripts/gate.sh` on 2026-11-23. It guards the rule that a Ctrl-C to the whole process group lets the verb end and the box pass its exit code (3) through. Anyone who runs the gate can meet the red. A sibling entry covers the same class in the other binary: `a_terminal_ctrl_c_reaches_the_script_once` (`tests/cli_py.rs`).

**Symptom:** `tests/cli_box.rs:1560:5: assertion left == right failed: the box passes the verb's exit code through; left: Some(130); right: Some(3)`. The assertion that the cleanup line reached the caller (line 1557) passed. The test took 0.596 s. LEAN lane of the same run: 13744 of 13744 passed. DEFAULT lane: `13842 tests run: 13841 passed, 1 failed`.

**Reproduction:** not reproduced. Seen once, in a full `./scripts/gate.sh` on the shared checkout with `git rev-parse HEAD` = `2be92c980750456fb7862197f4b1146958fb241a` (the commits of the repo-memories S1 plan, B1 to B5, are in it; none touches a signal, a verb run or `tests/cli_box.rs` apart from two string edits and one new test of `add`). Run alone afterwards on the same tree: 8 of 8 passed (`cargo test --test cli_box -- --exact <name>`), so the load of the full lane matters. An uncontended pass does not clear the test.

**Root cause:** not found. What the helper `interrupt_a_running_verb` (`tests/cli_box.rs`, around line 1507) shows: the verb prints `started` only after it installed its SIGINT and SIGTERM handlers, and the test sends `kill -s INT -- -<pid>` to the whole group after it read `started`. The verb printed `cleanup-line` (the assertion at 1557 passed), so its handler ran. Exit code 130 is the code of a process that ended on SIGINT, so the BOX process ended with 130 instead of passing the verb's 3 through. Open question: whether the box process had installed its own signal watch (`signals::Watch`) when the group signal came, or whether it took the signal on a path that ends with 130 while the verb was already ending.

**Evidence:** gate output of 2026-11-23: `FAIL [0.596s] (12885/13842) codescout::cli_box a_ctrl_c_to_the_whole_group_lets_the_verb_end_and_its_cleanup_line_reaches_the_caller`; `GATE EXITS -> FMT=0 CLIPPY=0 LEAN=0 DEFAULT=100`.

**Fix:** none yet.

**Tests added:** none; the failing test is the guard.

**Resume:** run the test in a loop under load (`scripts/with-slot.sh cargo test --test cli_box -- --exact <name>` a few hundred times, with a parallel build running) and record how often the code is 130. Then read where the box installs `signals::Watch` relative to the spawn of the verb.
