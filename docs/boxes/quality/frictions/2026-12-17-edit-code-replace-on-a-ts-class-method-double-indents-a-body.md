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

## Now

Re-read 2026-12-21 at the bytes of HEAD 523642634; still open, for one shape. The cited commit 6eeffb52d is a box commit, not an edit_code fix, and src/tools/symbol/edit_code.rs has no commit since 2026-12-15. Replay in a throwaway TypeScript repository (class `Svc`, 2-space members): three body shapes land right (a doc at column 0 with a column-0 body; an already-indented body; a `@param` doc at column 0). A fourth double-indents: the first line `/** mixed doc */` at column 0 and the later lines already at column 2, the shape a `symbols include_body` copy has; the result has `run(` at column 4 and `return` at column 6 in a file whose members sit at column 2. Path: `checked_rebase` (edit_code.rs ~1734) -> `rebase_body` -> `reindent_to` (src/util/text.rs:399); `shift_source` (text.rs ~405) takes the minimum code-line indent (0) and shifts every line by 2, and the first-line guard does not fire because the first line is at 0. The only test of the shape, `bug031_..._typescript` (tests/bug_regression.rs:194), is a top-level function and `#[ignore]`. Workaround: `reindent:false`.
