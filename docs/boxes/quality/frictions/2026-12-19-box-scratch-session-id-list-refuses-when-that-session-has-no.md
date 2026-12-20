---
kind: entry
status: fixing
title: box scratch --session <id> list refuses when that session has no scratch box, so a reader that asks whether a stopped session left entries gets exit 2, not an empty list (70 refusals in 7 days of one repository; 42 from the subagents of one coordinator that followed one brief line)
created: 2026-12-19
entry_kind: friction
friction_kind: other
log:
- '2026-12-19 inbox created codescout:057726c4-5f3a-4fa1-bfe0-2f9e242043a7'
- '2026-12-20 inbox -> fixing fix/triage-wave-a-b (82fc04fa5)'
session: 057726c4-5f3a-4fa1-bfe0-2f9e242043a7
severity: low
status_since: 2026-12-20
tool: box
---

No detail given.

## Now

Fixed on branch `fix/triage-wave-a-b` in commit `82fc04fa5`: `scratch --session <id> list` now returns exit 0 with an empty list and names the session and checked boxes directory (text and `--json`). Non-list verbs keep refusing with exit 2. Pending Rust test run (disk slots currently full) and merge/rebuild verification.
