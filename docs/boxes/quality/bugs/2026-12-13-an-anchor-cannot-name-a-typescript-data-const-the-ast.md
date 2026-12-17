---
kind: entry
status: fixed
title: 'An anchor cannot name a TypeScript data const: the AST extractor skips it, so path#NAME is refused while symbols lists it as Constant'
anchors:
- src/ast/parser.rs#extract_ts_symbols sha256:18cc9d6b615c36cf0d7a2e68da3945f73d93f94e371020822da00b92599f6930
closed: 2026-12-13
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:4db54285-1511-4bec-ba47-85be9346cb31'
- '2026-12-13 open -> fixed codescout:e9c710d3-2133-418f-9ac9-90446b88c0c1'
severity: med
status_since: 2026-12-13
---

**Seen:** 2026-12-12, external consumer repository, codescout 0.15.0, filling a box whose entries anchor at prompt texts. `codescout box <key> add --anchor src/brain.ts#BRAIN_SYSTEM_APPEND` (an `export const` holding a template string) is refused with "symbol `BRAIN_SYSTEM_APPEND` not found in the file". `symbols(path)` on the same files lists such consts as `Constant` (for example `src/sleep/mine.ts`: `Constant SYSTEM L114-130`).

**Repro:** in a scratch repository, `src/p.ts` holds `export const SYSTEM = "b";` and `export function f() { return 1; }`, both committed. `--anchor src/p.ts#SYSTEM` is refused (exit 2); `--anchor src/p.ts#f` is filed.

**Cause:** `symbol_text` (`src/librarian/lifecycle/anchor/mod.rs`) resolves a symbol through `crate::ast::extract_symbols_from_text`. The TypeScript arm of `extract_ts_symbols` (`src/ast/parser.rs:1443-1475`) keeps a `lexical_declaration` only when its value is an `arrow_function` or a `function_expression`; "plain data consts are skipped". The `symbols` tool answers from the LSP, which reports them. So the two symbol sources disagree, and the error says "not found" for a symbol the agent just saw listed.

**Impact:** a prompt, a table or a config held in a const can be anchored only at the whole file. Measured in the external consumer: a `surface` entry anchored at the function `groupSystem` missed a change of the const `AGAINST_SYSTEM` it appends (external consumer commit 5ab3c1f), and an entry anchored at the whole file was flagged by a change that did not touch its text. Whole-file anchors give false suspects; function anchors miss changes.

**Fix direction:** let the anchor resolver see top-level `const`/`let` declarators of any value (TS and JS), either in the AST extractor behind a flag the anchor path sets, or in an anchor-only pass, so the change does not add data consts to `edit_code` and `symbols` output if that skip is wanted there. At least, the refusal could say that a data const is not an anchorable symbol, and point to the whole-file form.

## Closed

Fixed in 95e5c2de9: anchor resolution (symbol_text and path:N) uses extract_anchorable_symbols_from_text, which keeps top-level const/let bindings of any value as Constant. The symbols listing and edit_code keep the narrow extractor. Tests: ts_data_consts_are_anchorable_but_not_listed, a_typescript_data_const_can_be_anchored.
