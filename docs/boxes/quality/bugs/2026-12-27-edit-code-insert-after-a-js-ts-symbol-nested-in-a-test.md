---
kind: entry
status: fixed
title: 'edit_code insert after a JS/TS symbol nested in a test callback is refused: "cannot determine end"'
closed: 2026-12-28
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-28 open -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-28
---

**Symptom:** `edit_code(insert, position=after)` on a `const` inside a `test("…", () => { … })` body is refused: "cannot determine end of 'sum' for insert-after — the file parses cleanly, but the AST does not pinpoint this symbol's end".

**Reproduction (0.15.0, 2026-12-28):** the file of [[2026-12-27-edit-code-can-never-edit-a-js-ts-test-callback-symbol-the]]; symbol `sum`.

**Field:** 15 refusals with this message in 30 days, each in its own symbol: 12 on JavaScript or TypeScript names, 3 on Rust `impl` blocks. Only the callback case is reproduced here; the other causes are not read.

**Wanted:** the AST extractor surfaces the declarations inside an arrow function that is a call argument, or the end comes from the enclosing node.

## Closed

Fixed on fix/js-ts-callback-symbols (c663dde7b, 654714c91, 7dfa66ef6; Opus r4 APPROVE; merged into experiments). Added JS/TS AST end-line resolution in src/symbol/callback.rs (split into find_js_ts_own_end_line and strict find_js_ts_insert_after_end_line) covering declarations nested inside callbacks, preserving multi-line destructuring ranges, resolving TS overload sets to their tail implementation, and refusing unsafe line-splice boundaries (for headers, non-last declarators, one-line blocks).
