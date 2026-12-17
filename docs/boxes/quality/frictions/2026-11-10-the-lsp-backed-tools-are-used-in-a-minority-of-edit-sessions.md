---
kind: entry
status: open
title: The LSP-backed tools are used in a minority of edit sessions
created: 2026-11-10
entry_kind: friction
fr: FR-4
friction_kind: other
severity: med
status_since: 2026-11-10
tool: references, call_graph, symbol_at
---

## FR-4 — The LSP-backed tools are used in a minority of edit sessions

**Valid:** dated 2026-11-10

**Kind:** other (adoption) · **Tool:** `references`, `call_graph`, `symbol_at` · **Severity:** med

**Status:** open

107 of 462 sessions (23%) called `references`, `call_graph` or `symbol_at`. Of 250 sessions with an edit, 75 (30%) called `references` or `call_graph` at some point, and 35 (14%) did so before the first edit. For subagents the before-first-edit share is 11% (24 of 224). The corpus holds 260 `references`, 130 `call_graph` and 7 `symbol_at` calls against 50,904 `run_command` calls. Cost and trust look like stronger drivers than unawareness: `references` has a p90 of 15.7 s and 43 of 260 calls took 10 s or more, and 5 of 7 `symbol_at` successes say "no definition resolvable". The `symbol-navigation` guide reached 233 sessions.

**Fix (one part only):** `cf3595fb2` (patch-id `e9cc7aeb4f8bb69739e365ed6f077f381b683d46`) makes the client declare `textDocument.callHierarchy` to `typescript-language-server`, in `LspClient::initialize` and in the mux handshake. Verified on 2026-11-12 with an `initialize` probe of four installed servers: `callHierarchyProvider` is absent from `typescript-language-server` without the declaration and `true` with it; pyright, gopls and rust-analyzer return `true` either way. So only that server is sent it. kotlin-lsp and jdtls were not probed and keep what they have always seen. This removes one cause of tree-sitter-only `call_graph` on TypeScript. It does not address adoption or the cost of the first call, and it does not show that the LSP edges are better than the tree-sitter edges for TypeScript. Both stay open: the latency side is a decision about pre-warming rust-analyzer (see memory `research/lsp-cold-start-latency-20261110`), which needs a measurement on a quiet machine. Live check on a rebuilt server (2026-11-12, binary built 13:49 EET): in a scratch TypeScript project (`tsconfig.json`, `src/a.ts` with `target`, `src/b.ts` with `caller` and `outer`), `call_graph(symbol=target, direction=callers)` returned `caller → target (depth=1, lsp)` and `outer → caller (depth=2, lsp)`. Not shown: the same call on a binary without `cf3595fb2`, so the `ts` before is the ledger's earlier reading and not a paired run here; one project, one call; no larger TypeScript tree. Status stays open: adoption and first-call cost are untouched.

**Re-measured 2026-12-17** (`.codescout/usage.db`, table `tool_calls`, window 2026-11-26 to 2026-12-17 UTC, parent sessions only: rows with a `cc_session_id` and no `agent_id`; read-only SQL in Python). 715 sessions; 56 (8%) called `references`, `call_graph` or `symbol_at`. Of 123 sessions with an `edit_code`, `edit_file` or `create_file` call, 39 (32%) called one of the three at some point and 13 (11%) did so before the first edit. The 2026-11-10 figures were 30% and 14% over another session set, so compare loosely. `references`: 776 calls, 112 (14%) took 10 s or more, against 43 of 260 (17%) before. `call_graph`: 8 calls. `symbol_at`: 46 calls, 1 of them 10 s or more. Adoption did not move. The share of `symbol_at` answers "no definition resolvable" was not re-measured. `status` stays `open`.

**Detail:** [[lsp-tools-are-used-by-a-minority-of-edit-sessions]]

**Index row:** | FR-4 | 2026-11-11 | med | other | references, call_graph, symbol_at | open | **The LSP-backed tools are used in a minority of edit sessions** — 14% call `references`/`call_graph` before the first edit |
