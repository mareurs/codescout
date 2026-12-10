---
kind: entry
status: fixed
title: read_file refuses a Markdown range with only its start line
closed: 2026-12-10
created: 2026-12-10
entry_kind: bug
log:
- '2026-12-10 fixed created codescout:anonymous'
severity: low
status_since: 2026-12-10
anchors:
- src/tools/markdown/read_markdown.rs#read sha256:602c452b27aa6f2e142d7aaca4a362f67e510f54b23ca529db1a6be463bfcf72
---

## Summary

On the Markdown route, `read_file` refused a lone `start_line` or `offset` even though the tool declared a 50-line default. The offset form was observed in [[2026-12-08-edit-file-edits-string-and-read-file-end-line-alone-refusals]].

## Reproduction

On a Markdown file with at least 53 short lines, call `read_file` with `start_line=4` or `offset=4`. Before the fix each call answered `both start_line and end_line are required`. The new regression test reproduced the refusal against the old routing at `cd02cc4ba`.

## Fix

Use the shared 50-line default when the Markdown route receives a starting line and the end is omitted. The public schema describes the same default for a lone offset.

## Tests added

`read_file_on_markdown_defaults_a_start_or_offset_to_fifty_lines` in `src/tools/read_file.rs` checks the exact slice for both parameter spellings. Both Rust configurations in `scripts/gate.sh --check` passed. A standalone MCP server built from the change returned exactly lines 4 through 53 for both calls.

## Fix provenance

- **SHA:** e0b43e4ef0121f3726c4944c302e293e6821389b (experiments)
- **patch-id:** 1c5745b286f198369d5526856b196e44dc1c30b7
