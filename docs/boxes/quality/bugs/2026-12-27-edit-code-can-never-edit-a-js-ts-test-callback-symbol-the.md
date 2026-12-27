---
kind: entry
status: open
title: 'edit_code can never edit a JS/TS test("…") callback symbol: the position check looks for the name with " callback" in the source line'
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
severity: med
status_since: 2026-12-27
---

**Symptom:** `edit_code` replace or insert on a symbol that `symbols` lists as `test("adds two numbers") callback` is refused: "expected near line 3 but that line is unrelated code — LSP positions are likely stale after a prior edit". The hint (call `symbols(path)`, retry) cannot help.

**Reproduction (0.15.0, 2026-12-28):** a fresh git repository with one TypeScript file, never edited:

    import { test } from "node:test";

    test("adds two numbers", () => {
      const sum = 1 + 1;
    });

`symbols(path)` gives `Function test("adds two numbers") callback L3-5`. `edit_code(replace)` and `edit_code(insert, after)` on that symbol both fail. The file is not stale.

**Cause (read):** `validate_symbol_position` (`src/symbol/query.rs`) accepts the start line only when it contains `sym.name`. The TypeScript language server makes up the name `test("adds two numbers") callback`; the source line holds `test("adds two numbers", () => {`, so the text is never there.

**Field:** 9 of 9 `edit_code` calls on a `… callback` symbol failed in 30 days (at least 3 sessions, one TypeScript project); no such call succeeded.

**Wanted:** the check accepts a synthesized callback name when the line holds its call head (`test("adds two numbers"`). A test with a really stale position must stay refused.
