---
kind: entry
status: open
title: 'read_file markdown start_line alone: box find missed, search_by_description found'
created: 2026-12-15
entry_kind: friction
log:
- '2026-12-15 open created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
status_since: 2026-12-15
---

**Searched:** box find "read_file markdown start_line heading" (0 hits); search_by_description "read_file markdown start_line only without heading returns window of lines" (hit the 2026-12-10 bug entry); grep start_line in src/tools/read_file.rs; read_file.rs:5423 test
**Found in:** src/tools/read_file.rs:5423 (test read_file_on_markdown_defaults_a_start_or_offset_to_fifty_lines); docs/boxes/quality/bugs/2026-12-10-read-file-refuses-a-markdown-range-with-only-its-start-line.md (says refused; code defaults to 50 lines)
**Worth keeping:** a box find on a multi-word phrase misses; search_by_description on the question found the answer in one call.
