---
kind: entry
status: fixed
title: 'edit_code can never edit a JS/TS test("…") callback symbol: the position check looks for the name with " callback" in the source line'
closed: 2026-12-28
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-28 open -> landed codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-28 landed -> fixed codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
severity: med
status_since: 2026-12-28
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

**Fix, merged into `experiments` on 2026-12-28 (`2d1b910a6`, `c62b45d9d`), installed the same day:** for such a name the check rebuilds the name from a parse of the current bytes (`src/symbol/callback.rs`) and accepts only one whole call statement on exactly those lines.

**Refused on purpose:** an arrow that starts on a later line than `test(`, two callbacks with one name in the same place, a call under a braceless `for`, `if` or `else`, and a replace that sends only the function.

**Checked:** 751 unit tests of the symbol tools. A build of the branch before the last rebase, with typescript-language-server: replace, insert after and remove were correct, also after a change on disk just before the edit. In a sample of 70,465 callback symbols of local files, every accepted one is a whole statement by the syntax tree of TypeScript.

**Left:** [[2026-12-28-edit-code-replace-on-a-js-ts-test-callback-accepts-a-body]] and [[2026-12-28-symbols-name-refuses-the-name-of-a-js-ts-test-callback-that]]. The nested `const` of [[2026-12-27-edit-code-insert-after-a-js-ts-symbol-nested-in-a-test]] is not part of this fix.

**Close when:** a replace on a `… callback` symbol works on the installed binary.

## Fix provenance

- **SHA:** `2d1b910a6168ba5509bf08a48eb636a0700f5914` (`experiments`)
- **patch-id:** `cfea56e33c020c9ff501fe88941624ffe79faf82`

## Closed

Verified on the installed binary `4f48d1c84`, 2026-12-28, in a fresh TypeScript repository: replace and insert after on `test("adds two numbers") callback` gave a correct file, and its tests pass under `node --test`. Remove on a test under a braceless `for`, and a replace with only the function, are refused and the file stays as it was. The fix is `2d1b910a6` and `c62b45d9d`; the full gate was green.
