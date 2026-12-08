---
kind: entry
status: open
title: read_file on a markdown path with offset and no limit or end_line is refused with "both start_line and end_line are required"
created: 2026-12-08
entry_kind: residual
log:
- '2026-12-08 open created codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
status_since: 2026-12-08
---

Source: [[2026-12-08-edit-file-edits-string-and-read-file-end-line-alone-refusals]]. usage.db row 2026-11-28 15:29:04 (build 93b7b316b, which contains e5ca4843d): input {"path": ".../task-2-report.md", "offset": 1}, refused with "both start_line and end_line are required".

Reproduced 2026-12-08 in this session: read_file(path="docs/RELEASE.md", offset=1) answered {"ok": false, "error": "both start_line and end_line are required", "hint": "Provide both start_line and end_line ..."}.

This is not the end_line-alone shape that e5ca4843d repairs. Decision for the operator: should offset alone on markdown read from that line to the end, or open the heading map? Same repair family as e5ca4843d (silent, like offset and limit).
