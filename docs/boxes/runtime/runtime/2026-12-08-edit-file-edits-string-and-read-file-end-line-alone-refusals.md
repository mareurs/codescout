---
kind: entry
status: open
title: edit_file edits-string and read_file end_line-alone refusals, measured 2026-12-08 on this checkout usage.db
created: 2026-12-08
entry_kind: measurement
log:
- '2026-12-08 open created codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
status_since: 2026-12-08
topics:
- tool-refusals
---

Measured 2026-12-08 with sqlite3 -readonly on .codescout/usage.db (this project only), called_at in UTC. Day 0: edit_file 2026-11-28 10:45:00, read_file 2026-11-28 09:32:13.

**edit_file** (fix 9f912bdd9): 3400 calls after day 0, 6 refusals "edits could not be read as an array of edit objects" (2026-12-02 x3, 2026-12-04 x2, 2026-12-07 x1). Baseline: 37 in 20 days (about 1.9 a day); now 6 in 10 days (about 0.6 a day). Every one of the 6 starts with `[{"new_string">` and every codescout_sha (deaed089e, 78b614764, b7528f677, 3e140e84f) contains 9f912bdd9 (git merge-base --is-ancestor), so no old binary. I did not run the repair rule on the 6 strings, so I do not know whether each has other damage (the baseline had 14 of 37 that did) or a path the repair misses. Rows with no input_json: 0 of 6.

**read_file** (fix e5ca4843d): 10888 calls after day 0, 0 refusals "end_line provided without start_line". Target met. One refusal of another shape: 2026-11-28 15:29:04, build 93b7b316b (contains e5ca4843d), input {"path": ".../task-2-report.md", "offset": 1}, message "both start_line and end_line are required". That is a markdown path with offset and no limit or end_line.

What this cannot see: a model that now succeeds leaves no row, so a low count does not prove the fix was needed.

## Now

The Markdown offset-only refusal is fixed in `e0b43e4ef` (patch-id `1c5745b286f198369d5526856b196e44dc1c30b7`). `offset` and `start_line` now select the same 50-line default window when the end is omitted. The regression test and a live MCP probe each verified lines 4 through 53 for both forms. See [[2026-12-10-read-file-refuses-a-markdown-range-with-only-its-start-line]] for the reproduction.

On December 10, a read-only SQLite query selected this checkout's `tool_calls` rows where `tool_name = 'edit_file'` and `error_msg LIKE 'edits could not be read as an array of edit objects%'` from 2026-11-28 10:45:00 through 2026-12-10 00:00:00 UTC, end exclusive. It returned the six refusals already seen by December 8. Replaying separator repair, literal line-feed escaping, and a duplicate-key check on the extracted `edits` strings yielded three complete text batches and three still-invalid JSON strings. This replay measures parsing.

Fix `5cd889eaa` (patch-id `3c71c4979f354e3bde65ed3d0ed9151eb53aaef5`) handles the three multiline shapes. See [[2026-11-28-edit-file-edits-arrives-as-a-string-whose-first-key-lost-its]] for the fix and verification.
