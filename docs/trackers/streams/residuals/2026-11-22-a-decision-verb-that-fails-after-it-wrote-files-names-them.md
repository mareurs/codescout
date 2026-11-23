---
kind: entry
status: done
title: A decision verb that fails after it wrote files names them and their commit line only inside the hint, with no structured field under --json
closed: 2026-11-23
created: 2026-11-22
direction: box
entry_kind: finding
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-23 open -> done codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: Opus re-review of cecf7431d (fix round for the supersede/reaffirm partial-write residual)
status_since: 2026-11-23
---

`refused_after_writes` (src/cli/boxes/write.rs) appends two lines to the hint of a refusal: `written and recorded for codescout box flush: <paths>` and `written and not committed: <git add ... && git commit ...>`. Under `--json` they live only inside the `hint` string. The success answer of the same verbs has structured fields (`commit`, `commit_not_printed`, `pending`, `closed`, `anchors`), so a script that reads the refusal must parse the hint text. Fix direction: add `written`, `recorded` and `commit` fields to the refused JSON object of the decision verbs, and a test that reads them.

The round-1 and round-2 reviews of the fix both raised it as Minor; the fix commits answer it with a test of the hint text only.

## Closed

Fixed on experiments by f6687fc17: a refusal of supersede or reaffirm that wrote files carries written, recorded, and (when a file is left) commit and commit_not_printed under --json, named as the success answer names them; the hint text is unchanged. Tests: write.rs a_json_refusal_of_a_supersede_that_wrote_in_a_box_that_is_not_batched_lists_the_files_and_the_line, a_json_refusal_of_a_supersede_that_wrote_in_a_batched_box_lists_the_recorded_files, a_json_refusal_with_files_left_and_no_commit_line_says_why_and_a_refusal_without_writes_has_neither.
