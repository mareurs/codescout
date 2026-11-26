---
kind: entry
status: live
title: What does rust-analyzer's workspace/symbol actually return for a query, with no codescout in the path?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- lsp
---

**Measures:** What rust-analyzer's `workspace/symbol` **actually returns** for a query: total symbols, how many lie in-tree, how many are named exactly the query, and an LSP-`SymbolKind` histogram. Drives rust-analyzer over stdio directly, with **no codescout in the path**

**Run:** `codescout py <attached probe-ra-ws-symbol.py> <project-root> <query> [<query>…]` — waits 90s for indexing before asking

**Know before you run it:** **It exists because every reading taken THROUGH codescout is confounded**: a query the LSP answers with nothing falls through to the tree-sitter arm, and the two arms' output is not distinguishable from outside — so "the symbol was found" says nothing about which mechanism found it. A "range format" tell (bare line number vs a range) looks like it discriminates and does not: that is set by **match count**, since small result sets take the focus/auto-inline render. Spawns a SECOND rust-analyzer against the same project, so it costs a full index — do not run it casually on a shared machine. The 90s wait is load-bearing: rust-analyzer answers `workspace/symbol` before indexing completes and answers it differently, so a short wait measures the partial index. Baseline 2026-09-12 (toolchain `1.97.1`): `parse` → **11** symbols, 6 in-tree, **0** named `parse`, no `Function` kind at all, while eight `pub fn parse` exist in-tree; `classify` → 73 symbols, **6** named exactly, functions included. So it is **not** a blanket types-only rule, and the two queries' difference is a rust-analyzer question this probe measures rather than explains. `parse#` returns exactly **128** — a cap — whose names do not contain the query, so `#` is not "the same query plus functions"
