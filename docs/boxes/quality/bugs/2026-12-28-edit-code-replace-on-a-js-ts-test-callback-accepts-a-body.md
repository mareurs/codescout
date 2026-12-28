---
kind: entry
status: fixed
title: edit_code replace on a JS/TS test callback accepts a body with no call in it, and the test is gone with status ok
tags:
- edit_code
- typescript
closed: 2026-12-28
created: 2026-12-28
entry_kind: bug
log:
- '2026-12-28 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-28 open -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-28
---

**Found 2026-12-28** in the review of the fix for [[2026-12-27-edit-code-can-never-edit-a-js-ts-test-callback-symbol-the]], live on a build of that fix with typescript-language-server.

**Symptom:** the lines of `test("adds") callback` hold the whole call `test("adds", () => {…});`. A replace whose body holds no call deletes the test and answers `ok`. Accepted bodies, each run live: `const x = 1;`, `() => {…},` (a trailing comma) and `() => {…} as any`. An empty body and a body of comments are also accepted (reported, not shown in a run). `export default () => {}` is not recognised by the check (read, not run).

**Already refused by the fix:** a body that is one bare function: `() => {…}`, `async () => {…};`, `function f() {}` (`is_bare_function`, `src/symbol/callback.rs`).

**The likely one** is the trailing comma: an agent copies the function out of a call that spans several lines.

**Compare:** the same replace on a function, class or method is refused and the file restored. On a top-level `const` it is accepted, as here.

**Smallest fix, not built:** for a callback symbol, require that the parsed body holds a call statement at its top level. That replaces `is_bare_function` and covers every case above.

## Closed

Fixed on fix/js-ts-callback-symbols (c663dde7b, 654714c91, 7dfa66ef6, 8d647dd3b; Opus r4 APPROVE; merged into experiments). Replaced is_bare_function with callee-chain matching in has_callback_call_statement, refusing bodies without a matching top-level callback call (including inner test statements, regex .test() assertions, trailing commas, type assertions, comments, and bare functions).
