---
id: '5d4beb19912f03bd'
kind: bug
status: open
title: codescout box dies at once on Ctrl-C or SIGTERM, so a verb loses its cleanup output or never learns of the signal
tags:
- cluster/guard-narrower-than-its-name
opened: 2026-11-21
owner: marius
severity: low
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
Not started. Option: install the same `Forwarding` in `run_verb_with` and keep the tee alive until the child ends, so the cleanup output reaches the caller. `signals` would need to be visible to `src/cli/boxes`.

## Tests added
N/A — not fixed.

## Workarounds
None for the lost output. Run the script with `codescout py` directly when its cleanup output matters.

## Resume
Extend `tests/cli_box.rs` with a test that sends SIGINT to the box and expects the verb's cleanup line on the box's stdout (RED first), then use `signals::Forwarding` in `run_verb_with`.

## References
`src/cli/py/signals.rs`, `src/cli/boxes/run_verb.rs`, `src/cli/py/run.rs`; plan `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md`; memory `research/python-script-runner-state-20261117`.
