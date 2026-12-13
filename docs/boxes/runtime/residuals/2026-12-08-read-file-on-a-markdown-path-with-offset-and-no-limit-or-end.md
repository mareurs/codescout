---
kind: entry
status: done
title: read_file on a markdown path with offset and no limit or end_line is refused with "both start_line and end_line are required"
closed: 2026-12-13
created: 2026-12-08
entry_kind: residual
log:
- '2026-12-08 open created codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
- '2026-12-13 open -> done codescout:e9c710d3-2133-418f-9ac9-90446b88c0c1'
status_since: 2026-12-13
---

Source: [[2026-12-08-edit-file-edits-string-and-read-file-end-line-alone-refusals]]. usage.db row 2026-11-28 15:29:04 (build 93b7b316b, which contains e5ca4843d): input {"path": ".../task-2-report.md", "offset": 1}, refused with "both start_line and end_line are required".

Reproduced 2026-12-08 in this session: read_file(path="docs/RELEASE.md", offset=1) answered {"ok": false, "error": "both start_line and end_line are required", "hint": "Provide both start_line and end_line ..."}.

This is not the end_line-alone shape that e5ca4843d repairs. Decision for the operator: should offset alone on markdown read from that line to the end, or open the heading map? Same repair family as e5ca4843d (silent, like offset and limit).

## Closed

Verified live 2026-12-13: read_file(path="docs/RELEASE.md", offset=1) reads the file from line 1; it is no longer refused. Fixed by e0b43e4ef (the default line window applies to Markdown reads). A whole-file read with force=true on the same file still returns an outline that says why force did nothing and gives the range call (259ae9be0).
