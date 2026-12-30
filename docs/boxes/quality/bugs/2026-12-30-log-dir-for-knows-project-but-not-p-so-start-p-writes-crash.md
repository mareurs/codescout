---
kind: entry
status: fixed
title: log_dir_for knows --project but not -p, so start -p writes crash.log and the debug logs under the cwd
closed: 2026-12-30
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:46cdbba8-110b-45da-857b-94a43c02f8ca'
- '2026-12-30 open -> landed codescout:46cdbba8-110b-45da-857b-94a43c02f8ca'
- '2026-12-30 landed -> fixed codescout:46cdbba8-110b-45da-857b-94a43c02f8ca'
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

## Fix provenance

- **SHA:** `a7e73897e1159ab4a471dd06badf7ca3a0eeec88` (`experiments`)
- **patch-id:** `bbe1958d11c4b50a0b7e226b076f23db88b13b83`

## Closed

`log_dir_for` reads `-p <dir>`, `-p=<dir>` and `-p<dir>`. Test `the_log_dir_follows_an_existing_project_argument_and_falls_back_to_the_cwd`, red before the fix and green after. Whether this explains the core of pid 2204945 stays unproven.
