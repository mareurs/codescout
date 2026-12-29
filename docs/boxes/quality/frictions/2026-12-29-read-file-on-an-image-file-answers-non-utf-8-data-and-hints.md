---
kind: entry
status: inbox
title: read_file on an image file answers 'non-UTF-8 data' and hints tree; it does not say that the harness's own reader shows images
created: 2026-12-29
entry_kind: friction
friction_kind: other
log:
- '2026-12-29 inbox created codescout:badd7ed3-be0e-4e55-964c-b3a6262988bd'
session: badd7ed3-be0e-4e55-964c-b3a6262988bd
severity: low
status_since: 2026-12-29
tool: read_file
---

A session asked read_file for a PNG screenshot (2026-12-29). The answer: "file contains non-UTF-8 data (binary file?)", hint "read_file only works with text files. Use tree to check file types." Neither names a way to view the image, so the call cost one turn before the session used the harness's native Read.
