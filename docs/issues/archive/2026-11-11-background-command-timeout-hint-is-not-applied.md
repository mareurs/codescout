---
id: '2c11739e2305288f'
kind: bug
status: fixed
title: Background command response reports a converted timeout that its detached path does not consume
tags:
- cluster/unclassified
- run-command
- diagnostic-contract
closed: 2026-11-11
opened: 2026-11-11
owner: marius
severity: low
unverified: 'No elapsed-deadline probe of a detached job was run: the missing deadline is read from source. Not checked on a rebuilt server.'
---

# Background timeout hint names an unapplied duration

## Summary

An actual run_command call with run_in_background true and timeout_secs172800 returned timeout_hint saying the input looked like milliseconds and was converted to172s. Current MAIN source parses the timeout before dispatch, but its detached branch calls spawn_background_command without a timeout argument; that supervisor waits for the child without a deadline. The response therefore suggests a duration that this source path does not apply.

## Class fit

Provisionally unclassified. The defect concerns diagnostic meaning at a detached execution boundary, rather than proof that a command timed out early or that a running process was lost. It can cause an agent to make unnecessary cancellation decisions.

## Symptom (Effect)

The response to the owned reviewed-campaign continuation returned the172s hint. The parent inspected source before cancelling anything and found the detached path does not consume that timeout. No process was stopped or relaunched on this hint, and no paid admission was bypassed.

## Reproduction

Observed call: python3 -B .superpowers/sdd/2026-11-10-campaign-integration/continue_reviewed_campaign.py, run_in_background true, timeout_secs172800, job@bg_00000035 on server212011. Record /home/marius/.cache/cc-tmp/codescout-bg/212011-9acd60fe-bg_00000035.json. The hint is an observed response, not a measured deadline expiry.

## Root cause

Verified 2026-11-12 against current source. `parse_timeout_input` (`src/tools/run_command/mod.rs`) reads a `timeout_secs` above 86,400 as milliseconds and returns the conversion hint, and it returns a hint for `0` too ("using default of 30s"). `RunCommand::call` attaches that hint to every response shape. `run_command_inner` returns `spawn_background_command(resolved_command, &work_dir, ctx)` at `src/tools/run_command/inner.rs:726`, before the foreground `Duration::from_secs(timeout_secs)` at line 879. `spawn_background_command` has no timeout parameter, and its supervisor awaits `child.wait()` with no deadline. So no timeout was applied to the detached job, and the hint named a duration nothing used.

The test below reproduces the observed reply on current source: a background call with `timeout_secs: 172800` returned `timeout_hint: "timeout_secs: 172800 looks like milliseconds — converted to 172s.…"`. This settles the source half of the earlier caveat. The installed binary of the campaign run was not compared.

## Evidence

Actual response plus source bodies read in this session. No synthetic long sleep or elapsed-deadline probe was run.

## Fix

A background call (`run_in_background: true`) drops `timeout_hint` (`src/tools/run_command/mod.rs`, three lines after `run_in_background` is parsed). It does so for the oversize value and for `0`: neither is applied to a detached job. The foreground call keeps both hints. No execution deadline was changed, as the experiment required.

Not done: documenting that a detached job has no deadline. A caller who passes a short `timeout_secs` with `run_in_background` still gets no deadline and no note.

## Fix provenance

- **SHA:** `42efda661` (`experiments`)
- **patch-id:** `cf3a788e6872e5bbc172712ff82d5070fe60ecc9`

## Tests added

`a_background_job_carries_no_timeout_hint_because_no_timeout_applies` (`src/tools/run_command/tests.rs`). It was red before the change, with the hint above in the background reply, and it is green after. For `172800` and for `0` it also asserts the foreground call keeps its hint.

Gate on 2026-11-12: format, LEAN and DEFAULT green in one run. The clippy lane in that run failed to compile a peer's half-written file (`call_edges/cache.rs`). Both clippy variants were then re-run alone and were clean.

## Resume

Fixed and committed. Two checks are left: an elapsed-deadline probe of a detached job (a short `sleep` with a short `timeout_secs`, to confirm it is not killed), and a call on a rebuilt server. Then clear the `unverified` field.

The bug's opener wrote this about the campaign that met the hint, and this fix does not change it: the experiment uses its registered per-invocation deadlines and financial guards. Continue the single owned continuation job; no duplicate pilot.
