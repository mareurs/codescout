---
kind: entry
status: open
title: 'edit_file still refuses 6 collapsed edits strings after the repair of 9f912bdd9: find which have other damage and which the repair misses'
created: 2026-12-08
entry_kind: residual
log:
- '2026-12-08 open created codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
status_since: 2026-12-08
---

Source: [[2026-12-08-edit-file-edits-string-and-read-file-end-line-alone-refusals]]. 6 refusals after day 0 in usage.db (2026-12-02 x3, 2026-12-04 x2, 2026-12-07 x1), all starting `[{"new_string">`, all on builds that contain 9f912bdd9. Four of the six end in `"}]` and look whole; one ends in `}` and one holds nested escaped quotes.

Next: run `repair_collapsed_edit_separators` (src/tools/edit_file/mod.rs) on the six stored `input_json` strings (usage.db, tool_calls, called_at at or after 2026-12-02 11:44, tool_name edit_file, error_msg like 'edits could not be read%'). A string that parses and is still refused is a path the repair misses: file a bug. A string with other damage is expected, and this residual then closes.
