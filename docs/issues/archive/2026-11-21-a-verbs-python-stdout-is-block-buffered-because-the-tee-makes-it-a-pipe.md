---
id: 9404ecc5a7f6ccc6
kind: bug
status: fixed
title: a verb Python stdout is block-buffered through codescout box, because the tee makes it a pipe, so a line without flush reaches the caller only at exit
tags:
- cluster/unclassified
closed: 2026-11-22
opened: 2026-11-21
owner: marius
severity: low
unverified: 'CLEARED 2026-11-22. Was: the full gate had not run on 8408d0413. It ran on 2026-11-22: FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0, Python 2279 passed and 7 skipped. Still not measured at a terminal.'
---

# BUG: a verb Python stdout is block-buffered through codescout box, because the tee makes it a pipe, so a line without flush reaches the caller only at exit

## Summary
`run_verb_with` gives the child `codescout py` a pipe for stdout, and the script inherits it. (`run_script` pipes only stderr, so a direct `codescout py` at a terminal is not affected.) Python block-buffers stdout when it is not a terminal. A verb that prints progress with `print(...)` and no `flush=True` shows nothing until it ends or fills the buffer.

## Class fit
Classes checked: `cluster/value-correct-in-a-frame-its-name-does-not-state` fails because no name states a frame; `cluster/instrument-omits-the-dimension-that-grows` fails because no instrument is involved; `cluster/lazy-warmup-bills-the-first-caller` fails because the delay is not a start-up cost. Candidate class for a second instance: the new class named in `2026-11-22-through-codescout-box-a-verb-stdout-and-stderr-lines-arrive.md` ("a layer inserted between a process and its reader changes a property the reader relied on"). `isatty` seeing a pipe is a third instance, already recorded as a known cost in plan B.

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
Python's rule: stdout is line-buffered on a terminal and block-buffered on a pipe. The box (`src/cli/boxes/run_verb.rs`) pipes both streams of the child `codescout py` through a tee (`src/cli/tee.rs`), which keeps the last 4,096 bytes of each, so the script never sees a terminal. `run_script` (`src/cli/py/run.rs`) pipes stderr only; its stdout is the one the box gave it. Recorded as a known cost in the doc comment of `run_verb_with` ("a verb that tests `isatty` on them sees a pipe"). Measured 2026-11-21: `python3 -c 'print("a"); time.sleep(2); print("b")'` read through a plain `subprocess` pipe delivers `a` after 2.0 s, so the pipe, not the box, is the cause. The difference for a terminal user (before the tee, the script's stdout was the terminal) is not measured.

## Evidence
The measurement above.

## Hypotheses tried
1. **Hypothesis:** setting `PYTHONUNBUFFERED=1` in the child environment fixes it. **Test:** the regression test below, RED without the variable (no line within 10 s) and GREEN with it. **Verdict:** confirmed.

## Fix
Done in `8408d0413`: `run_verb_with` sets `PYTHONUNBUFFERED=1` on the child it starts (`src/cli/boxes/run_verb.rs`). `run_script` is not changed, because its stdout is not a pipe of its own. A descendant that the script starts inherits the variable; that only makes its stdout unbuffered.

## Tests added
Checked on the rebuilt release binary (2026-11-22 10:16): a verb that prints `early-line` without a flush and then sleeps 8 s. The caller read `early-line` after 0.3 s, and the verb ended after 8.3 s. Without the fix the line would have arrived at the end.

`a_verb_line_printed_without_a_flush_reaches_the_caller_before_the_verb_ends` in `tests/cli_box.rs`. The verb prints one line, then waits for a file that the test writes only after it has read that line, so the test has no clock dependence except a 10 s timeout. RED before the fix (10.27 s, "no line within 10 s while the verb was still running"), GREEN after (`cli_box`: 62 passed). Gate on 2026-11-22, all lanes exit 0 (`FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0`, Python 2279 passed).

## Fix provenance

- **SHA:** `8408d0413` (`experiments`)
- **patch-id:** `37612b5a07c51aa9ee86813ff78dd1f6cf387369`

## Workarounds
A verb prints with `flush=True`, or runs with `python -u` semantics.

## Resume
N/A — fixed and archived.

## References
`src/cli/tee.rs`, `src/cli/boxes/run_verb.rs`, `src/cli/py/run.rs`; plan `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md`.
