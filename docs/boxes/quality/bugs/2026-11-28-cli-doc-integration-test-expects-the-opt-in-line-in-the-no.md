---
kind: entry
status: fixed
title: CLI doc integration test expects the opt-in line in the no-repository refusal
anchors:
- tests/cli_doc.rs#cli_create_and_read_in_a_repository_that_is_not_opted_in_are_refused_and_make_no_derived_db sha256:9a6a8d849783bebc557041b2c43b645a89692f0d6a1e149fb630d74565b2ee24
closed: 2026-11-28
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
- '2026-11-28 open -> landed codescout:anonymous'
- '2026-11-28 landed -> fixed codescout:anonymous'
status_since: 2026-11-28
---

## Summary

The lean integration gate on 2bc503d10 plus the public get_guide change fails the CLI doc refusal test. It exercises a real repository without opt-in and a directory without a repository; it currently expects the ignore-file remedy in both.

## Symptom

The no-repository `doc find` exits with “this directory is not a git repository” and tells the caller to run the call in a repository or run `git init`. The common assertion in `tests/cli_doc.rs` additionally expects `/.codescout/derived.db*`.

## Reproduction

Run `./scripts/with-slot.sh cargo test --no-default-features --test cli_doc -- cli_create_and_read_in_a_repository_that_is_not_opted_in_are_refused_and_make_no_derived_db` on base 2bc503d10. The lean gate exhibited the failure at candidate 1cc912aef, which leaves the CLI doc implementation and integration test unchanged relative to that base.

## Root cause

The test requires the same remediation in both branches. The read refusal implemented in `src/librarian/tools/mod.rs` at d199eff07 describes the missing repository prerequisite before telling the caller how to proceed. The ignore-file remedy is for an existing repository.

## Fix

Keep the refusal and no-derived-database checks for both cases. Require the opt-in line for the repository and the existing Git prerequisite checks for the other directory. No production behavior change.

## Tests added

Amend the existing CLI integration assertion to check each case's own remedy.

## Resume

Verify on the next full integration gate.

## Fix provenance

- **SHA:** `68923a3306bb4a87bcc89c9ab8a912f5e9b790dd` (`experiments`)
- **patch-id:** `58aad6d26df4d0b1187303c569ff5106cba2a60e`

## Closed

The CLI fixture now asserts the opt-in file pattern for the repository and the Git prerequisite for the non-repository directory. Both still refuse the call and leave no derived database. The amended test passed in both full Rust integration lanes on the merged change.
