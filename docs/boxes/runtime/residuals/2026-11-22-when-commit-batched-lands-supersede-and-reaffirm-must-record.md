---
kind: entry
status: done
title: 'When commit: batched lands, supersede and reaffirm must record every file they write'
closed: 2026-11-23
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-23 open -> done codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: final review of the box timeline, 2026-11-22
status_since: 2026-11-23
---

**Open.** `supersede` and `reaffirm` print one commit line naming every file they wrote (the new entry first, then each closed old). Under `commit: batched` (branch `feat/box-batched-commits-20261122`, not yet merged) a verb must call `record_write` for each file, and `BatchRecord { box, path, .. }` takes any repository path while the folder check applies only to the new-entries commit. Without that, a supersession would leave a closed old decision outside the batch. Read in the implementer's report of Task 7, not run.

What would close it: when that branch merges, make both verbs record each written file, and add a test that a batched supersession records the new entry and each closed old.

Also open: no test runs a multi-path `commit_line` through the repository hooks (`src/cli/boxes/write.rs`, the guard-script test passes one path); reading `scripts/post-index-change-stage-log.sh` says a multi-path line is recorded per path.

## Closed

Both parts are done. Recording: supersede and reaffirm record every file they write under commit: batched (merged earlier, 19b05b5ff and the partial-write fixes). Hook test: 400fbfd98 runs the printed line of two files through the repository hooks (the_printed_line_of_two_files_commits_through_the_repos_own_commit_guard); the multi-path line passes, with no defect.
