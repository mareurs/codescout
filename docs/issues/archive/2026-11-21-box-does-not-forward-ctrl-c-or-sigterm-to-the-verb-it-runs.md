---
id: 181cb7f616cec1a7
kind: bug
status: fixed
title: codescout box dies at once on Ctrl-C or SIGTERM, so a verb loses its cleanup output or never learns of the signal
tags:
- cluster/guard-narrower-than-its-name
closed: 2026-11-22
opened: 2026-11-21
owner: marius
severity: low
unverified: 'CLEARED 2026-11-22. Was: the default gate lane was not green on the fix. Full gate of 2026-11-22 on a8d2c17a1: FMT=0 CLIPPY=0 LEAN=0 (12287 passed) DEFAULT=100 (12383 of 12385 passed). The 2 failures were native_provenance_fence::tests::a_lock_kept_by_a_child_of_a_dead_owner_is_named_as_such and server_exit_record::a_server_that_is_sent_sigterm_writes_that_into_its_slot; both passed when run alone, the second in 0.9 s at load average 15 after failing at 13 s at load average 83. No commit between the last passing run of the second and this gate touched code on the server''s SIGTERM path (the only src/server.rs change is a doc comment), but load as the cause is the best explanation, not a proof. No single full gate run of this tree has had all lanes at 0. The two untested cases and the unexplained first LEAN=100 are written in Tests added.'
---

# BUG: codescout box dies at once on Ctrl-C or SIGTERM, so a verb loses its cleanup output or never learns of the signal

## Summary
`codescout py` forwards SIGINT, SIGTERM and SIGHUP to the script it runs (`src/cli/py/signals.rs`). `codescout box <key> <verb>` runs the same script through a child `codescout py`, but the box process has no signal handling. A Ctrl-C ends the box at once, and the cleanup output of the verb has no reader. A SIGTERM sent to the box alone never reaches the script.

## Class fit
The signal forwarding is documented as what "the runner" does while it waits for a child (`src/cli/py/signals.rs:1`). The box is a second runner of the same scripts, and it is outside that coverage. The trait is the class trait: a guard whose coverage is narrower than the name it carries. It differs from other members in that the missing coverage is a whole second entry point, not a missing input of the guarded check.

## Symptom (Effect)
Measured 2026-11-21 with the installed binary, a fixture box `l` and a verb `slow.py` that prints `started`, sleeps, and on SIGINT or SIGTERM prints `cleanup-line` and writes a marker file:

```
[group-sigint]     box_exit=-2   stdout_after_signal=''  script_cleanup_marker_written=True
[box-only-sigterm] box_exit=-15  stdout_after_signal=''  script_cleanup_marker_written=False
```

- SIGINT to the whole process group (what a terminal's Ctrl-C does): the box is killed by the signal (exit -2, not 130). The script ran its cleanup (the marker exists), but `cleanup-line` never reached the caller.
- SIGTERM to the box process alone (a supervisor): the box is killed (exit -15). The script's handler did not run in the next 1.5 s (no marker).

## Reproduction
The probe is `signal-probe.py` in the session scratchpad of 2026-11-21 (not kept in the repository): it builds a fixture project like `tests/cli_box.rs::fixture` (`.git` dir, `docs/trackers/ledgers/l/readme.md`, `.codescout/scripts/l/slow.py`), starts `codescout box l slow` in its own session, reads `started`, sends the signal, and reads the rest. Commit at measurement: `ac236872e` plus the rebuilt binary.

## Environment
Linux, `codescout box` from the rebuilt binary of 2026-11-21, Python verb script.

## Root cause
`run_verb_with` (`src/cli/boxes/run_verb.rs:136`) spawns `codescout py … <script>` with piped stdout and stderr, tees both, and calls `child.wait()`. It installs no handler, and `signals` is a private module of `src/cli/py` (`mod signals;` in `src/cli/py/mod.rs:15`), used only by `run_script` and the env step. The default action of SIGINT and SIGTERM ends the box. The pipes the box held are then closed.

## Evidence
The two lines above. In the group case the script was also signalled by the kernel (the same group), so only its output is lost. In the SIGTERM case nobody signals the script.

## Hypotheses tried
1. **Hypothesis:** the child `codescout py` forwards the signal, so the script cleans up. **Test:** the probe above. **Verdict:** true for the group SIGINT case only, because the kernel signals the whole group. For a SIGTERM to the box alone it is false (no marker). Not measured: whether the orphaned `py` and script keep running until they finish.

## Fix
Done in `065467bbb`: `run_verb_with` starts the child under `signals::Watch` (the module is now `pub(crate)` in `src/cli/py/mod.rs`), as `codescout py` does. A signal that a process sent goes on to the child, the box does not end at it, the tee keeps copying until the child ends, and the verb's own exit code is the result. A signal the kernel sent to the whole group is not sent again (it already reached the child).

## Tests added
In `tests/cli_box.rs`: `a_sigterm_to_the_box_alone_reaches_the_verb_and_its_cleanup_line_reaches_the_caller` and `a_ctrl_c_to_the_whole_group_lets_the_verb_end_and_its_cleanup_line_reaches_the_caller`, over the helper `interrupt_a_running_verb`. The verb prints `started`, then waits; on SIGTERM or SIGINT it prints `cleanup-line` and exits 3. Both tests were RED before the fix ("the cleanup line was lost: \"\"") and are GREEN after (`cli_box`: 64 passed).

Checked on the rebuilt release binary (2026-11-22 10:16, `signal-probe.py` of the Symptom section, run unchanged): `[group-sigint] box_exit=3 stdout_after_signal='cleanup-line' marker=True` and `[box-only-sigterm] box_exit=3 stdout_after_signal='cleanup-line' marker=True`. Before the fix these were exit -2 and -15, no output, and no marker in the SIGTERM case.

Not tested: the process-group SIGHUP case, and a second signal that arrives while the verb is already cleaning up (`Watch` forwards each signal a process sends and never escalates, so a verb that ignores the first signal is never killed by the box). Not explained: the first full gate after the buffering fix (`8408d0413`) showed LEAN=100 and its failing test names were lost because the output was cut with `tail`; the lean lane has passed on every run since (12277, 12287).

## Fix provenance

- **SHA:** `065467bbb` (`experiments`)
- **patch-id:** `dbc5cffbc298ea0631fba27b3273a1dee39fe9c9`

## Workarounds
None for the lost output. Run the script with `codescout py` directly when its cleanup output matters.

## Resume
N/A — fixed and archived.

## References
`src/cli/py/signals.rs`, `src/cli/boxes/run_verb.rs`, `src/cli/py/run.rs`; plan `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md`; memory `research/python-script-runner-state-20261117`.
