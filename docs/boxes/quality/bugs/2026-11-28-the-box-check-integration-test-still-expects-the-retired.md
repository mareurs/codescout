---
kind: entry
status: fixed
title: The box check integration test still expects the retired 2000-byte readme budget
anchors:
- tests/cli_box.rs sha256:464bab5915b228b43c0f3c301eb0e8fedb046ee0afbafcb41371f8d25d97151c
closed: 2026-11-28
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
- '2026-11-28 open -> landed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-11-28 landed -> fixed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
status_since: 2026-11-28
---

## Summary

The box check integration test keeps the old 2,000-byte fixture after the production budget increased to 3,000 bytes.

## Symptom

`check_reports_a_readme_body_above_2000_bytes_through_the_binary` expects exit 1 for a 2,001-byte README, while the CLI exits 0 and prints `no findings.`

## Reproduction

Run the lean lane of `./scripts/gate.sh --check` on 7c9c143c67819271cd5c1daf919fb9ce380ac29c, based on dfcdb18229dc5b516c213dd35db04c3a8e86b8cd. The test and budget files are identical in that base and candidate.

## Root cause

The production limit in `src/cli/boxes/readme.rs` and the unit tests in `src/cli/boxes/check.rs` moved to 3,000 bytes, but the binary-level test in `tests/cli_box.rs` still assumes 2,000.

## Evidence

The gate's lean lane reports 14,576 passes and this one failure. The candidate's two root-verb tests passed.

## Fix

Keep the same binary-level assertions for human output, JSON, and exit codes. Exercise the 3,000-byte boundary at 3,000 and 3,001 bytes.

## Tests added

Update the existing binary-level boundary test.

## Resume

Verify the updated integration test and rerun the gate before fast-forward.

## Fix provenance

- **SHA:** `fd794842657103540cbee34aaa5afe04aa191e63` (`experiments`)
- **patch-id:** `2777e5be5bb7c9da43ef326e7f941da387f19b6a`

## Closed

Fixed in fd7948426: the integration test check_reports_a_readme_body_above_3000_bytes_through_the_binary expects the 3000-byte budget and the note from 2700 bytes. tests/cli_box.rs passes: 323 passed.
