---
kind: entry
status: in-force
title: '`symbols(path)` Routes to LSP When Available — Not Always Tree-Sitter'
anchors:
- src/ast/parser.rs sha256:a1b2f2d4e81d8051becd197904d6b310a6344dea9fb9742a4efde1d2e45309c0
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-02-21
status_since: 2026-12-21
---

`symbols(path)` uses the LSP (rust-analyzer/gopls/tsserver) when a client is available for the file, and falls back to the tree-sitter extractor (`src/ast/parser.rs::extract_symbols_from_source`) only when none is. LSP clients start lazily, so the same file can hit tree-sitter early and the LSP later.

Tells the output came from the LSP (unverified against current code):
- Rust: an `impl S [Object]` container symbol appears (the extractor emits no impl symbol and merges impl methods up to the parent).
- Go: methods named `(*Stack[T]).Push` (LSP) vs `Stack/Push` name_path (extractor).
- TS: arrow-fn consts reported as `Constant`, including plain data consts (the extractor emits function-valued consts as `Function` and skips data consts).

To verify a tree-sitter extractor fix, do NOT trust `symbols(path)`:
- Unit-test `extract_symbols_from_source` directly, or
- Run `edit_code` on a previously-dropped symbol. `edit_code` resolves via LSP then AST-confirms the end line (`ast_confirmed_end_line` in `src/symbol/edit.rs` -> `extract_symbols_from_source` -> `find_ast_end_line_in` in `src/symbol/query.rs`). A successful insert where pre-fix returned "AST parse failed" is the proof.
- Datapoint: for the 2026-06-04 extractor-coverage fixes, `symbols` showed LSP output for all; `edit_code` on `my_macro` / impl `Output` was the real proof.

## Reaffirmed

2026-12-21: Checked src/ast/parser.rs (95e5c2de9 added a separate anchor-only pass for TS/JS data consts while keeping extract_symbols_from_source narrow for symbols and edit_code); ast_confirmed_end_line and find_ast_end_line_in remain intact.
