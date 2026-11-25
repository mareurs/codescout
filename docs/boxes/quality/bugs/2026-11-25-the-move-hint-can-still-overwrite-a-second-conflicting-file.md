---
kind: entry
status: fixed
title: The move hint can still overwrite a second conflicting file silently, and two comments of the attach fix are stale
anchors:
- src/cli/boxes/promote.rs sha256:4086097da79b0d292d1893ef83a86b9f163155792f3a0897071bfd31e7f9d3ad
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
Minors of the re-review of d600b1211.
- `move_entry_files` (files.rs ~913-934) returns at the first destination file of other bytes, so the hint of `files_failed` (promote.rs ~1067) names one cause. With two conflicting files, an agent that clears one and runs `mkdir -p B/ && cp -R A/. B/ && rm -r A/` loses the second file silently.
- The hint test (promote.rs ~2109-2150) does not check that the hint names the cause (`split_once(", then run: ")` matches either way), nor the missing-parent case, the only one `mkdir -p` changes. `why` appears twice, in the reason line and in the hint.
- Stale text: the comment at files.rs ~388 says "an untracked file of these bytes is copied again" and the doc of `copy_planned` (~281) says "not unchanged"; the filter is now "destination does not exist". The test comment at rewrite.rs ~2345 says the same.

## Fix
Collect every conflict into the error, or make the command refuse to clobber (`cp -R -n A/. B/ && diff -r A/ B/ && rm -r A/`). Fix the three comments and add the two test assertions.

## Resume
Start with the all-conflicts error, then the test.

## Fix provenance

- **SHA:** `8bcd30b2968d232b47a02ae17db2aed6c6fa70a5` (`experiments`)
- **patch-id:** `ce9b7478c880efd1e981da1cde782cbc841fed27`

## Closed

Fixed in 8bcd30b29: `move_entry_files` collects every destination file of other bytes into one error (test move_entry_files_names_every_conflicting_destination_and_moves_nothing, red before); the three stale comments say "destination does not exist" / "not unchanged"; the hint test now asserts the cause is named before the command, and a new test (the_move_command_of_a_failed_move_creates_a_missing_parent) runs the printed command after clearing a missing-parent cause. `why` still appears in both the reason line and the hint; left as it is.
