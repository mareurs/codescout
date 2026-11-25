---
kind: entry
status: wontfix
title: end has no test for a failed move when no .gitignore line was added
anchors:
- src/cli/boxes/end.rs sha256:7aef40f19026cf2607f41d3d06e0f574946bd5846ad38f7bf11fe2555c41a123
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> wontfix codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
`end.rs:579` wraps `move_failed` in `with_gitignore_note(.., gitignore)`. Only the branch with an added line has an `end`-level test. A change that passes `true` there is caught only by luck, because `a_failed_move_leaves_no_empty_archive_folder_and_names_the_next_step` calls `move_failed` directly. Found by the re-review of the second fix wave.

## Fix
Add an `end` test: a move that fails with `.hidden/` already ignored must not print the `.gitignore` commit line.

## Resume
Copy the test at `end.rs:1662` and drop the line setup.

## Closed

Not reproducible on experiments HEAD, and no test can be written: commit 4cee51707 (box collections) removed the move from `end`. `src/cli/boxes/end.rs` has no `move_failed`, no `with_gitignore_note` and no `.gitignore` handling; `end` writes `ended` and moves nothing (cli_box end_writes_ended_and_moves_nothing). The entry describes the code of the branch feat/box-json-dir-hot-cap-20261124 from before that change. The remaining callers of `with_gitignore_note` (write.rs, write/rewrite.rs, promote.rs) have end-level tests of both branches.
