---
kind: entry
status: fixed-verified
title: edit_code replace on a TS class method double-indents a body that starts with its own /** doc */ (attributes:[]); reindent:false needed
closed: 2026-12-21
created: 2026-12-17
entry_kind: friction
friction_kind: other
log:
- '2026-12-17 inbox created codescout:6f8626b7-5c3e-4981-9fcd-4638299fcc7f'
- '2026-12-20 inbox -> fixing codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
- '2026-12-21 fixing -> fixed-verified codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 6f8626b7-5c3e-4981-9fcd-4638299fcc7f
severity: low
status_since: 2026-12-21
tool: edit_code
---

Not reproduced on build 6eeffb52d (2026-12-18): a TS class method replaced with attributes:[] and a body that starts with its own /** doc */ landed at the right column in three shapes: a single-line doc at column 0, a multi-line doc already indented, and a multi-line doc with @param at column 0. The filing session left no call input. File the exact body and the target indentation to reopen.

## Now

Re-read 2026-12-21 at the bytes of HEAD 523642634; still open, for one shape. The cited commit 6eeffb52d is a box commit, not an edit_code fix, and src/tools/symbol/edit_code.rs has no commit since 2026-12-15. Replay in a throwaway TypeScript repository (class `Svc`, 2-space members): three body shapes land right (a doc at column 0 with a column-0 body; an already-indented body; a `@param` doc at column 0). A fourth double-indents: the first line `/** mixed doc */` at column 0 and the later lines already at column 2, the shape a `symbols include_body` copy has; the result has `run(` at column 4 and `return` at column 6 in a file whose members sit at column 2. Path: `checked_rebase` (edit_code.rs ~1734) -> `rebase_body` -> `reindent_to` (src/util/text.rs:399); `shift_source` (text.rs ~405) takes the minimum code-line indent (0) and shifts every line by 2, and the first-line guard does not fire because the first line is at 0. The only test of the shape, `bug031_..._typescript` (tests/bug_regression.rs:194), is a top-level function and `#[ignore]`. Workaround: `reindent:false`.

Fixed on `experiments` in `9dda2a088`, merged as `9ade814a7` on 2026-12-21 (not gated, in no release): `first_code_base` in `src/util/text.rs` measures the first base on the first code line after the comments that open the block, so the fourth shape (a `/** doc */` at column 0, later lines already at the member column) is left as the caller placed it instead of shifted by the target; a dedented body that starts with a doc still shifts as one block. Evidence: two new unit tests failed first with the double indent (`run(` at column 4, `return` at column 6), then 68 tests of the module passed in a one-file crate (the slot pool refused a build: disk budget), and a mutation of the same-line `/* c */ code` branch is caught. `edit_code` itself was not run end to end, and `checked_rebase` has no test of this shape. Close when a replay of the fourth shape on a build that holds `9dda2a088` lands at the member column.

## Closed

Replayed through the MCP server (pid started 2026-12-21 10:52, after the 10:27 build of target/release/codescout that contains 9ade814a7 merged 01:30) on a throwaway TS repo: class Svc with 2-space members, edit_code replace of Svc/run with attributes [] and a body whose first line is `/** mixed doc */` at column 0 and whose later lines are at column 2. Result: `run(` at column 2, `return` at column 4, doc line kept at column 0 (block not shifted). Before the fix the first non-blank line (the comment, column 0) set the base and the whole block shifted by 2, landing `run(` at column 4. Fix: first_code_base in src/util/text.rs (9dda2a088, merged 9ade814a7). Residual: checked_rebase has no test of this shape; the full gate has not run on the merge.
