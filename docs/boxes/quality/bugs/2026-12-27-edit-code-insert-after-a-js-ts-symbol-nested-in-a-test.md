---
kind: entry
status: open
title: 'edit_code insert after a JS/TS symbol nested in a test callback is refused: "cannot determine end"'
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
severity: low
status_since: 2026-12-27
---

**Symptom:** `edit_code(insert, position=after)` on a `const` inside a `test("…", () => { … })` body is refused: "cannot determine end of 'sum' for insert-after — the file parses cleanly, but the AST does not pinpoint this symbol's end".

**Reproduction (0.15.0, 2026-12-28):** the file of [[2026-12-27-edit-code-can-never-edit-a-js-ts-test-callback-symbol-the]]; symbol `sum`.

**Field:** 15 refusals with this message in 30 days, each in its own symbol: 12 on JavaScript or TypeScript names, 3 on Rust `impl` blocks. Only the callback case is reproduced here; the other causes are not read.

**Wanted:** the AST extractor surfaces the declarations inside an arrow function that is a call argument, or the end comes from the enclosing node.
