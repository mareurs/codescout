---
kind: entry
status: done
title: 'Move the misplaced concepts to leaf modules inside the one crate: error, markdown, SymbolInfo, librarian adapter'
closed: 2026-12-07
created: 2026-12-05
entry_kind: decision
log:
- '2026-12-05 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-07 open -> done codescout:932ac8e9-8d09-4045-a04b-882f544e2e6a'
status_since: 2026-12-07
---

**What happened or what I chose:** Accepted by the operator on 2026-12-05. These moves replace the `cs-core` crate of the blueprint, which named unrelated concerns under one name.
1. `RecoverableError` leaves `crate::tools` for a leaf `error` module. Production imports of it from outside `tools`: `retrieval` 9 (`with_hint`), `librarian` 9, `memory` 8, `usage` 6, `lsp` 1, `symbol` 1.
2. The markdown section model (`tools::markdown::edit_markdown`, `tools::file_summary::HeadingQuery`) leaves `tools` for a leaf `markdown` module. `librarian` and `memory` use it.
3. `SymbolInfo` leaves `lsp::symbols`, so that `ast` is a leaf again: `ast` imports `crate::lsp::symbols` 3 times, although the blueprint says it has 0 upward imports.
4. `src/librarian/adapter.rs`, the bridge from `LibToolContext` to `crate::tools::Tool` (`impl crate::tools::Tool for LibrarianAdapter`, `adapters_for`), moves to the `tools` side, so the librarian does not depend on `Tool`.

**Context:** Production `crate::<module>` references (method: [[2026-12-08-v2-order-answer-the-product-question-with-a-code-intel]]): `librarian -> tools` 45, `tools -> librarian` 14, `memory -> tools` 11, `retrieval -> tools` 9, `usage -> tools` 8. The symbols behind them are the four above, plus `tools::session_key` and `tools::param_alias` in `librarian` (2 each), which step 4 should cover or name.

**Alternatives considered:**
- A `cs-core` crate with `RecoverableError`, `detect_worktree_info`, `OutputBuffer`, `TelemetrySink` and markdown sections. Rejected: a utils crate that every module would depend on, with no domain name.
- Leave the edges. Rejected: every later split, by crate or by feature, would start by untangling them.

**Consequences:** Easier: a later split becomes a file move. Harder: many `use` lines change, which collides with peer sessions that edit the same files; land each move as one commit with the gate green.

**Change scenario absorbed:** either outcome of the product decision: a code-intel crate or a box crate can be cut without a cycle.

**Revisit when:** a recount after the moves still shows a cycle between the code-intel core and `tools` or `librarian`.

**Confidence:** medium-high. The edges were counted; not every call site was read.

**Scope:** Covers module moves inside the `codescout` crate. It does not cover a new crate, feature gates, or `detect_worktree_info` (2 uses in `retrieval`, from `prompts`).

**Progress:**
- Step 1 landed 2026-12-05 in `74e0df1a6`: `src/error.rs` holds `Guidance`, `RecoverableError` and `RefusalKind`, verbatim, with no edge out; no re-export stays in `tools`. Edges into `tools`, before -> after: `retrieval` 9 -> 0, `lsp` 1 -> 0, `symbol` 2 -> 1 (`ToolContext`), `memory` 11 -> 3, `usage` 8 -> 2, `librarian` 45 -> 35.
- Step 2 landed 2026-12-06 in `5922ec9ce` (with `95f5c15de`, which deleted the old `frontmatter.rs` the first commit left behind): `crate::markdown` holds `headings` (heading parsing and section ranges, byte-identical), `section_edit` (the heading-addressed edit engine) and `frontmatter`. `tools` keeps the `edit_file` markdown tool, the file summaries and the JSON/TOML/YAML extraction. `markdown` imports only `crate::error` and `crate::util::markdown_fence`. Edges into `tools`: `librarian` 35 -> 23, `memory` 3 -> 0, `cli` 13 -> 7.
- Step 3 landed 2026-12-06 in `5cf5094b9`: `SymbolInfo` and `SymbolKind` live in the leaf `crate::symbol_model`, verbatim; the `From<lsp_types::SymbolKind>` conversion stays in `lsp`. `ast` imports only `symbol_model` from the crate. Not `crate::symbol`: `symbol` imports `ast` 14 times, so that home would make a cycle.
- Step 4 landed 2026-12-06 in `c67d13b28`: the MCP bridge (`adapters_for`, `LibrarianAdapter` and its `crate::tools::Tool` impl, the response summaries) moved to `src/tools/librarian_adapter.rs`; `librarian/adapter.rs` keeps the librarian's own side (`try_build_runtime_with`, `librarian_call_is_write`, `doc_call_can_write`, `is_mutating_doc_action`, `bridge_recoverable_error`), which the box CLI and `codescout call` also use. Edges `librarian` -> `tools` in code: 23 -> 3.
- **Result of the four steps:** `retrieval`, `lsp` and `memory` import nothing from `tools`; `ast` imports only `symbol_model`; `error`, `markdown` and `symbol_model` are leaves. Left in code: `librarian` -> `tools` 3 (`session_key::resolve_actor` twice, `rendezvous::parent_pid`), `symbol` -> `tools` 1 (`ToolContext`), `usage` -> `tools` 2. Each needs its own home before a crate split; none blocks the evals.
- **Residual edges cleared 2026-12-06:** `session_key` moved verbatim to leaf `src/session_key.rs` (0 crate imports; live anchors updated; the cross-repo check in `claude-plugins/codescout-companion/hooks/principal-stamp.test.sh` skipped after the move and reads the new path since claude-plugins:616eec97); `parent_pid()` moved from `src/tools/rendezvous.rs` to `src/platform/` (`unix.rs` + `windows.rs`); `resolve_range_via_document_symbols` moved from `src/symbol/query.rs` to its sole consumer `src/tools/symbol/symbols.rs`; `declared_effect` moved from `src/tools/run_command/mod.rs` to `src/usage/mod.rs`. Production edges into `crate::tools`: `symbol` 1 -> 0, `usage` 1 -> 0, `memory` 0, `retrieval` 0, `lsp` 0, `ast` 0; `librarian` 4 -> 1, not 3 -> 0 as `269ac1db5` says.
- **Correction 2026-12-06 (external consumer review of `269ac1db5`):** one production edge is left: `src/librarian/tools/mod.rs:135`, the field `progress: Option<Arc<crate::tools::progress::ProgressReporter>>` of the librarian's `ToolContext`. The count of step 4 missed it, so `librarian` -> `tools` was 4 there, not 3. Every other `crate::tools` path in these modules lies in a `#[cfg(test)]` module or a comment. `ProgressReporter` needs its own home before a crate split.
- **Last `librarian -> tools` edge cleared 2026-12-07:** `ProgressReporter` / `ProgressSink` / `PeerSink` moved verbatim to leaf `src/progress.rs` (0 crate imports; updated `src/librarian/tools/mod.rs:135`, `src/agent/project_sync.rs:31`, `src/server.rs`, `src/tools/`, and `.codescout/memories/claude-code-mcp-env.{md,anchors.toml}`). Production edges into `crate::tools` are now 0 across `librarian`, `memory`, `retrieval`, `lsp`, `ast`, `symbol`, `usage`, `markdown`, `config`, and `embed`.

**Unanchored:** a plan of module moves; each landed step names its commit above.

**Why it matters later:** It is the no-regret structural work that can start before the evals.
