---
id: '584fd4b14dce4330'
kind: bug
status: open
title: a verb Python stdout is block-buffered through codescout box, because the tee makes it a pipe, so a line without flush reaches the caller only at exit
tags:
- cluster/unclassified
opened: 2026-11-21
owner: marius
severity: low
unverified: Measured with a pipe reader; the comparison with the terminal behaviour before the tee is from Python rules, not run with the old binary.
---

# BUG: a verb Python stdout is block-buffered through codescout box, because the tee makes it a pipe, so a line without flush reaches the caller only at exit

## Summary
`run_verb_with` and `run_script` give the script a pipe for stdout. Python block-buffers stdout when it is not a terminal. A verb that prints progress with `print(...)` and no `flush=True` shows nothing until it ends or fills the buffer.

## Class fit
Classes checked: `cluster/value-correct-in-a-frame-its-name-does-not-state` fails because no name states a frame; `cluster/instrument-omits-the-dimension-that-grows` fails because no instrument is involved; `cluster/lazy-warmup-bills-the-first-caller` fails because the delay is not a start-up cost. Candidate class for a second instance: the new class named in `2026-11-21-the-tee-reorders-a-verbs-stdout-and-stderr.md` ("a layer inserted between a process and its reader changes a property the reader relied on"). `isatty` seeing a pipe is a third instance, already recorded as a known cost in plan B.

## Symptom (Effect)
Measured 2026-11-21 with the installed binary. The verb is:

```python
print("before-sleep")
time.sleep(3)
print("after-sleep")
```

```
buffering: first line 'before-sleep' arrived after 3.1s (script sleeps 3s after printing it)
```

The first line reaches a pipe reader after 3.1 s, at exit.

## Reproduction
`codescout box l buffered` in the fixture box of `tests/cli_box.rs::fixture` with `buffered.py` as above, read through a pipe, timing the first line. The probe was `stream-probe.py` in the session scratchpad of 2026-11-21 (not kept). Commit: `ac236872e` plus the rebuilt binary.

## Environment
Linux, CPython in the box's environment, a pipe reader. A terminal user is the case that matters; it was not run here.

## Root cause
Python's rule: stdout is line-buffered on a terminal and block-buffered on a pipe. The tee (`src/cli/tee.rs`) needs the script's streams as pipes to keep the last 4,096 bytes of each, so the script never sees a terminal. Recorded as a known cost in the doc comment of `run_verb_with` ("a verb that tests `isatty` on them sees a pipe"). Measured 2026-11-21: `python3 -c 'print("a"); time.sleep(2); print("b")'` read through a plain `subprocess` pipe delivers `a` after 2.0 s, so the pipe, not the box, is the cause. The difference for a terminal user (before the tee, the script's stdout was the terminal) is not measured.

## Evidence
The measurement above.

## Hypotheses tried
1. **Hypothesis:** setting `PYTHONUNBUFFERED=1` in the child environment fixes it. **Test:** not run. **Verdict:** deferred.

## Fix
Not started. Option: set `PYTHONUNBUFFERED=1` for the script in `run_verb_with` and `run_script`, and pin it with a test that reads the first line before the script sleeps.

## Tests added
N/A — not fixed.

## Workarounds
A verb prints with `flush=True`, or runs with `python -u` semantics.

## Resume
Write a failing test in `tests/cli_box.rs`: a verb that prints one line, sleeps 3 s and exits; the first line must reach the reader in under 1 s. Then set the environment variable.

## References
`src/cli/tee.rs`, `src/cli/boxes/run_verb.rs`, `src/cli/py/run.rs`; plan `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md`.
