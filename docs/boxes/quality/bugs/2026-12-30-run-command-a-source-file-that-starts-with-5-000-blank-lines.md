---
kind: entry
status: open
title: 'run_command: a source file that starts with 5,000 blank lines is buffered a second time'
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
severity: low
status_since: 2026-12-30
anchors:
- src/tools/command_summary.rs sha256:5e90eb1d09d1dca900e6d3d789f8017413f1ce7afed316a2dde8eaea111ef9bd
---

## Summary
A shell read of a source file whose first 5,000 or more lines are blank comes back as `@tool_*` with `buffered_bytes`, not as a page with `stdout_shown`.

## Evidence
A review ran it on 2026-12-30: 5,000 blank lines fail, 4,800 are fine. The cause is probable, not proven: in `truncate_lines_and_bytes` the blank lines use the whole budget, and the clip branch then adds a separator and a marker on top of it.

## Fix to try
Keep room for the separator and the marker in the clip branch. Every summary uses this function, so run all tests of `tools::command_summary` and `tools::run_command`.

## Done when
A test with 5,000 blank lines before one wide line failed before the fix, and the response now stays within the inline limit with no second buffer.
