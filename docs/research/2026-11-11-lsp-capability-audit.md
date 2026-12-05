---
kind: research
status: active
title: "LSP capability audit — what codescout wires, what servers offer, what agents did not ask for"
tags:
  - lsp
  - capabilities
  - frictions
---

# LSP capability audit — 2026-11-11

Companion to the frictions ledger ([`docs/trackers/frictions/index.md`](../trackers/frictions/index.md)). Question: which IDE operations could codescout add, and do agents reach for them? Source: a read-only code and `initialize`-probe audit by a Sonnet agent, plus checks by the lead. **Verified by the lead** is marked; everything else is the auditor's report and is labelled as such.

## What the transcripts say about demand

No agent was seen reaching for implementations, type definitions, code actions, organize-imports, extract, move or change-signature, and none complained about their absence (1,487 transcript files, 4 profiles, 2026-09-19 to 2026-11-10; the Sonnet transcript miner). Caveat: the corpus is the codescout repo, where agents know the 21 tools; outside agents may differ. **Treat this list as supply, not demand.** Build only what a measured friction or a named user need justifies.

Nearest signals: a hallucinated `glob` tool (11 calls, 4 sessions); post-edit `cargo check`/`clippy`/`tsc` by `run_command` (931 calls, 32 sessions, much of it gate-mandated); and the two-step `replace` then `rename` in 8 sessions.

## What the client wires (verified by the lead)

`src/lsp/client.rs` sends `workspace/symbol`, `documentSymbol`, `references`, `definition`, `hover`, `rename`, `didOpen`/`didClose`/`didChange`, `prepareCallHierarchy` and `callHierarchy/incoming|outgoingCalls`. The names `implementation`, `typeDefinition`, `declaration`, `completion`, `signatureHelp`, `codeAction`, `codeLens`, `foldingRange`, `selectionRange` and `prepareRename` appear only in the `is_idempotent_lsp_method` whitelist (`client.rs:96-113`). A grep over `src/` found no sender for them.

## Client capabilities and server answers (auditor; `initialize` probes in an empty directory)

The client declares almost nothing: `documentSymbol`, `references`, `definition` and `rename` with `prepareSupport` (`client.rs:1090-1192`, mux `process.rs:187-210`). No `callHierarchy`, `implementation`, `typeDefinition`, `codeAction`, `publishDiagnostics`, `workspaceEdit.resourceOperations` or `fileOperations`.

| | rust-analyzer | pyright | typescript-language-server | bash-ls | kotlin-lsp (full caps only) |
|---|---|---|---|---|---|
| prepareRename | yes | yes | yes | yes | yes |
| implementation | yes | **no** | yes | no | yes |
| typeDefinition | yes | yes | yes | no | yes |
| typeHierarchy | no | no | no | no | yes |
| callHierarchy | yes | yes | **only if the client declares it** | no | yes |
| codeAction kinds | quickfix, refactor.* | quickfix, source.organizeImports | organizeImports, removeUnused, fixAll, quickfix | quickfix | organizeImports, quickfix, refactor.extract.variable |
| diagnostics | pull | push only | push only | push only | pull |
| formatting | yes | no | yes | yes | yes |
| willRenameFiles | yes (`*.rs`) | no | yes | no | yes |

Consequence: TypeScript `call_graph` is always tree-sitter today (`client.rs:1839-1842` makes `prepare_call_hierarchy` return `Ok(None)` without the capability). jdtls timed out in the probe, so it is unverified. Kotlin behind the mux, and dynamic registration, were not probed.

Server-to-client requests, including `workspace/applyEdit`, are answered `result: null` and nothing is applied (`client.rs:507-520`). The mux forwards `applyEdit` to the `textDocument/rename` lock owner (`process.rs:729-747`). `publishDiagnostics` is never stored (`dispatch_lsp_message`, `client.rs:502-550`).

## Rename today (auditor; `do_rename`, `src/tools/symbol/edit_code.rs:643-1006`)

- Resolves a symbol by name path in one named file through `document_symbols`, then sends `textDocument/rename` at the selection start. Symbol-only: no locals, parameters, modules or files.
- `at_line` is read by `call` but not passed to rename, so two byte-identical name paths cannot be renamed.
- Applies the WorkspaceEdit file by file with rollback to the pre-image. Resource operations (`CreateFile`, `RenameFile`, `DeleteFile`) are silently dropped.
- No dry run, no `prepareRename` check. The response gives counts and a textual sweep (capped at 20 files, 2 previews each) that **reports** leftovers and does not rewrite them. It does not list the changed files.
- `status: "incomplete"` fires only when the LSP touched just the declaration file while other source files name the symbol.

## Doc drift found (auditor; not yet fixed)

- `docs/manual/src/tools/edit-code.md` says rename uses `workspace/rename`; the code sends `textDocument/rename`.
- The same page says rename "sweeps textual occurrences"; the sweep only reports.
- The same page omits the `at_line` and `attributes` parameters.
- `docs/manual/src/tools/call-graph.md` says callees through tree-sitter is "not supported"; `resolve_callees_via_ts` (`resolver.rs:585`) covers five languages.
- `call-graph.md` uses `Agent::new` as an example symbol; the tool wants `Agent/new` (normalisation not checked elsewhere).

## Candidates (auditor's sizes; none has measured demand)

| Feature | Shape | LSP method | Size | Key risk |
|---|---|---|---|---|
| Rename upgrades: `dry_run`, `at_line`, changed-file list | param on `edit_code` | `prepareRename` | S | very low; needs a mutation probe (dry run must not write) |
| Implementors | `symbol_at fields:["impl","type"]` or `references(mode="implementations")` | `implementation`, `typeDefinition` | S-M | pyright has none; a zero must name its scope (ADR 2026-08-27) |
| Signature help | `symbol_at fields:["sig"]` | `signatureHelp` | S | low value |
| References filters (tests, imports, group by symbol) | param on `references` | none (client side) | M | heuristics only |
| Diagnostics after an edit | field in edit responses, or a `diagnostics(path)` tool | `diagnostic` (rust-analyzer, kotlin); `publishDiagnostics` (pyright, tsls, bash) | L | needs a push store keyed by URI and a wait; rust-analyzer's cargo-check errors arrive by push |
| Code actions: organize imports, quick fix, extract | `edit_code(action=…)` | `codeAction` + `executeCommand` | L | command actions need `applyEdit` answered; the runtime requires `symbol` |
| File or module move with import updates | `edit_code(action="move")` | `willRenameFiles` + resource ops | L | the apply path drops `RenameFile`; pyright lacks it |
| Dead symbols | mode of `symbols` or `references` | `references`, bulk | M-L | false zeros (cold start, scan caps); public API, trait impls, macros |

Shared prerequisites: a new LSP method must be added to `LspClientOps` (`src/lsp/ops.rs:9-88`), `MockLspClient` (`mock.rs:244`), `NoopLsp` (`ops.rs:132`) and `client_ops.rs`. Code actions and file moves also need `workspace/applyEdit` answered with `{applied:true}` through the rename plan path, so extract `PlannedWrite` and the apply step into one helper. A new tool touches four prompt surfaces and may bump `ONBOARDING_VERSION`; the 2026-09-02 collapse favours action-dispatched tools.

## Recommended order

1. Fix the measured frictions first ([[2026-11-10-references-blames-a-warming-index-when-the-name-only-matches:FR-1]], [[2026-11-10-edit-code-still-uses-the-target-blind-worktree-guard:FR-6]], [[2026-11-10-agents-pass-a-sibling-tool-s-parameter-name:FR-11]], [[2026-11-10-a-rename-of-a-python-method-inside-replace-is-reported-as-a:FR-13]] in the ledger): they are small and have rows behind them.
2. Rename upgrades: smallest, and the one place where agents already use the feature (57 calls, 25 sessions).
3. Implementors: S-M, and the only candidate whose absence has an obvious emulation (`grep "impl … for"`, 3 greps in the corpus, so weak).
4. Diagnostics: highest agent value on paper (931 ad-hoc `cargo check` or `tsc` calls), but L, and demand is confounded by the gate that mandates those checks.

## Not verified

jdtls capabilities; Kotlin under codescout's own client and mux caps; dynamic registration; whether rust-analyzer's `willRenameFiles` handles module renames; behaviour of `references` and `call_graph` against live servers; whether `::` is normalised elsewhere; the macro claim in the rename manual.
