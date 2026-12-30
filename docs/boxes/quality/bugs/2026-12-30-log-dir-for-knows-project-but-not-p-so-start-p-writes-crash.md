---
kind: entry
status: open
title: log_dir_for knows --project but not -p, so start -p writes crash.log and the debug logs under the cwd
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:46cdbba8-110b-45da-857b-94a43c02f8ca'
severity: low
status_since: 2026-12-30
---

## Reproduction

Measured 2026-12-30: the same aborting `codescout start` from another directory writes `<project>/.codescout/crash.log` with `--project <dir>`, and `<cwd>/.codescout/crash.log` with `-p <dir>`.

## Cause

`log_dir_for` (`src/logging.rs`) reads the raw arguments, before clap, and matches only `--project` and `--project=`. The short form `-p` falls through to the cwd. By reading, the `--debug` logs take the same directory; I measured only `crash.log`.

## Impact

A crash record lands where nobody looks for it. It is a candidate reason for the core of pid 2204945 (`start -p ...`) in `2026-12-20-three-of-eleven-sigabrt-cores-of-codescout-have-no-crash-log`; not proven.

## Fix, proposed

Match `-p`, `-p=<dir>` and `-p<dir>` too, as clap accepts them, with a test for each form.
