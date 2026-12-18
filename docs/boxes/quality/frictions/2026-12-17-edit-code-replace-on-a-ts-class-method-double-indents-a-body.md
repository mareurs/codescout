---
kind: entry
status: inbox
title: edit_code replace on a TS class method double-indents a body that starts with its own /** doc */ (attributes:[]); reindent:false needed
created: 2026-12-17
entry_kind: friction
friction_kind: other
log:
- '2026-12-17 inbox created codescout:6f8626b7-5c3e-4981-9fcd-4638299fcc7f'
session: 6f8626b7-5c3e-4981-9fcd-4638299fcc7f
severity: low
status_since: 2026-12-17
tool: edit_code
---

Not reproduced on build 6eeffb52d (2026-12-18): a TS class method replaced with attributes:[] and a body that starts with its own /** doc */ landed at the right column in three shapes: a single-line doc at column 0, a multi-line doc already indented, and a multi-line doc with @param at column 0. The filing session left no call input. File the exact body and the target indentation to reopen.
