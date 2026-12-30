---
kind: entry
status: done
title: Stuck-chain hand-commit line in batch.rs omits git -C <root> when run from a subdirectory
closed: 2026-12-30
created: 2026-12-30
direction: box
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:39a178c4-a5d7-4638-9de0-0b2fffe5687f'
- '2026-12-30 edited:claimed_by codescout:39a178c4-a5d7-4638-9de0-0b2fffe5687f'
source: box-add-template-note-and-commit-subdir
status_since: 2026-12-30
---

Identified during `box-add-template-note-and-commit-subdir` (`ab56590c7`): while `uncommitted_readme_refusal` (`commit.rs`, `flush.rs`) and `say_not_recorded` (`record.rs`) now emit `git -C <root>` away from the root, `commit_by_hand` / `read_then_commit` in `src/cli/boxes/batch.rs` still emit root-relative `git diff` / `git commit` commands without `git -C <root>` when `box` or `box flush` runs from a subdirectory.

**Next step:** Pass `root` into `commit_by_hand` / `read_then_commit` in `src/cli/boxes/batch.rs` so they include `git -C <root>` when `cwd != root`.

## Closed

Fixed in `137974ec0`. `batch::judge_away` names the root (`git -C <root>`) in each command of a stuck reason when the reader does not stand in it, and the restore of a deleted file writes to the absolute path. Tests: `every_command_of_a_reason_names_the_root_for_a_reader_away_from_it`, `the_diff_a_stuck_reason_prints_shows_the_unrecorded_write` and `the_restore_a_stuck_reason_prints_runs_from_a_subdirectory` (run in a subdirectory), `a_root_stuck_line_away_from_the_root_keeps_the_whole_command_or_says_where_it_is`. Eight mutations of the fix, each killed.
