---
kind: entry
status: new
title: 'Module structure of src/: which concern owns which subtree (checked 2026-12-14)'
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 new created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
anchors:
- src/tools/mod.rs sha256:7f6adf0140aeb3cf7e9298d661b190c545eba961be19b28c38500ba592fb7313
- src/librarian/adapter.rs sha256:d10a8e075ce1f1729503279ff74539397d5c2746dd8c59637db9c59a62a8b825
- src/tools/librarian_adapter.rs sha256:35dc25d2e60ed657d968285bd6089ae790e2fa4c346d92e3943736e0bcac0528
- src/error.rs sha256:de1b83eda845e0d893b703b5b38bd9e47866a48adf364e1f80d18aacfebd8602
---

**Moved from the topic `architecture` on 2026-12-14.** Every path below was resolved against the tree that day, directory by directory (the earlier checks were 2026-09-08 and 2026-10-19). **`src/tools/` is grouped into subdirectories by concern, not flat.** The file lists below the top level are not exhaustive: about 50 files of the listed directories are not named (list a directory with `tree`).

Four paths of the earlier text no longer resolve, and two statements were wrong. Paths, written fenced so that `audit_doc_refs` does not read them as citations:

```
src/tools/markdown/frontmatter.rs   gone: the parsers are one module, src/markdown/frontmatter/ (2026-12-06, 2026-12-07)
src/librarian/frontmatter.rs        gone: same move
src/librarian/advertised.rs         deleted 2026-12-08 (doc and librarian are door-only)
src/librarian/tools/worktree.rs     now src/librarian/derived/worktree.rs
```

Statements: `RecoverableError` is defined in `src/error.rs`, not in `src/tools/core/`; and `adapters_for` is in `src/tools/librarian_adapter.rs`, while `src/librarian/adapter.rs` is the librarian's side of the host boundary.

```
src/
  server.rs          — CodeScoutServer (MCP ServerHandler), tool registry, request dispatch
  main.rs, lib.rs    — binary entry + library root
  agent/             — Agent, ActiveProject, project state, write locking, per-project config
  tools/
    mod.rs           — the module list; read this first, it is the authoritative index
    core/            — Tool trait, ToolContext (types.rs), guards.rs (worktree-write guards; `OutputGuard` lives in `tools/output.rs`),
                       params.rs, path_strip.rs (PATH_KEYS/ROOT_KEYS
                       allowlist walker), write_ack.rs, param_alias.rs,
                       response_fit.rs, guide_emit.rs, cap_probe.rs
    symbol/          — symbols.rs, references.rs, edit_code.rs, symbol_at.rs,
                       call_edges/, list_overview.rs, display.rs,
                       callers_check.rs, references_page.rs, scan_budget.rs
    semantic/        — semantic_search.rs, index.rs
    markdown/        — read_markdown.rs, edit_markdown.rs
    memory/          — per-project markdown memory (read, list, add, edit, drop, write, delete, reviewed; `read` with `query` searches by meaning; boxes are `codescout box`, and the box verbs `now` and `close` still answer but are not advertised)
    config/          — workspace activate/status/list  ← the `workspace` tool lives HERE
    edit_file/       — exact string replacement
    run_command/     — shell execution
    file_summary/    — file overview / heading maps
    create_file.rs, read_file.rs, grep.rs, grep_hidden_note.rs, tree.rs, output.rs, output_buffer.rs,
    guide.rs, guide_ledger.rs, library.rs, onboarding.rs,
    probe.rs, peer.rs, rendezvous.rs,
    section_coverage.rs, command_summary.rs, edit_repair.rs, file_group.rs,
    format.rs, guide_rearm.rs, hint_probe.rs, param_probe.rs,
    invocation_context.rs, libtest_compact.rs, file_page.rs, job_record.rs, self_path.rs,
    native_provenance_fence.rs, provenance_fence_context.rs, trusted_formatter.rs,
    write_report.rs, agent_records.rs, librarian_adapter.rs
```

`progress.rs` and `session_key.rs` sit at the top of `src/`, not in `src/tools/`.

**Two files were DELETED and must not be re-added to the flat-file list above** (a prior
version of this memory listed both, describing files that no longer exist). Fenced rather
than backticked, because `audit_doc_refs` reads a backticked path-shaped token as a live
citation and cannot tell a mention from a use:

```
src/tools/usage.rs   deleted
src/tools/ast.rs     deleted
```

Confirmed gone 2026-09-08: neither resolves on disk, and neither is declared in
`src/tools/mod.rs`. This is unrelated to the top-level `src/ast/` and `src/usage/`
directories, which are real,
separate modules declared in `src/lib.rs` (`src/usage/` is the MCP-call-only usage.db recorder;
`src/ast/` is unrelated AST tooling) — see the module list below.

```
  librarian/         — the librarian/artifact tool family over a per-checkout derived index
    derived/         — the derived index: built from a commit's markdown, rebuilt from the files
    text/            — committed-text grammars and the pure halves of the writers (no database)
    identity/ lifecycle/ tracker_migration/ — document keys, box entries, `codescout trackers`
    code_refs.rs     — which markdown files a tool other than the markdown scanner reads by path
    tools/           — one file per verb: artifact.rs, find.rs, get.rs, create.rs,
                       update.rs, mv.rs, delete.rs, rekey_prefix.rs, link.rs, graph.rs,
                       append_entry.rs, update_entry.rs, augment.rs, event_create.rs,
                       reindex.rs, context.rs, doctor.rs, link_scan/,
                       audit_doc_refs/, legibility_scan/,
                       tracker_design.rs, state_at.rs, workspace_state_at.rs, timeline.rs,
                       schema_validate.rs, constitution_check.rs,
                       scope.rs,
                       doctor/ (scope.rs)
                       (also present, not previously listed: librarian.rs, status.rs)
    augmentation_sidecar.rs, classify.rs, filter.rs, freshness.rs,
    ids.rs, statements.rs, workspace.rs, preview/, prompts/,
    adapter.rs (the librarian's side of the host boundary: builds the runtime, decides whether a call writes,
    carries a refusal as a `RecoverableError`; the MCP wrapper `adapters_for` is src/tools/librarian_adapter.rs),
    read_door.rs (the read door: judges every file the librarian reads against the deny-list
    and the door root), reindex_progress.rs, util.rs
  lsp/               — LSP client, mux, per-language servers, circuit breaker
  retrieval/         — vector backends, embedding config, reranker, transport
  prompts/           — source.md (two `@surface` blocks, each a run of `@seg` segments), builders.rs,
                       source.rs (surface extractor), retired_names.rs, guide_index.rs, guides/,
                       workspace_onboarding_prompt.md, README.md
  embed/             — embedding integration (delegates to codescout-embed crate)
  operator_rules/    — operator profiles + compiled-in rule ledger
  usage/             — usage.db recorder (MCP calls only — Bash work is invisible to it)
  ast/ symbol/ git/ fs/ config/ memory/ library/ legibility/ peer/ platform/
  migrate/ dashboard/ mcp_resources/ util/ cli/ bin/ engines/ observations/ server/ (test-only)
  map/             — the project map the session start prints (`MEMORY_ROWS`, `gather`)
  markdown/        — headings, section_edit.rs, prompt_assembly.rs, prompt_markers.rs, frontmatter/
  concept_search/ transcripts/
  error.rs (RecoverableError), workspace.rs, hardware.rs, heartbeat.rs, logging.rs, perf.rs,
  socket_discovery.rs, sqlite_vec_ext.rs, sqlite_wal.rs, symbol_model.rs
```

**Do not navigate from this listing — navigate with `symbols`.** A directory tree in prose
is a dated snapshot, and this one had rotted through a whole reorganisation without anything
failing. `src/tools/mod.rs` is the live index; `symbols(name=X)` finds a symbol wherever it
now lives. This section is here for orientation — which concern owns which subtree — not as
a path source.
