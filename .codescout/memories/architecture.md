# codescout — Architecture

## Module Structure (src/)

Verified against the tree 2026-09-08 (the `tools/` flat-file list, `tools/core/`, `librarian/`,
`librarian/tools/` and the top-level `src/` list re-checked 2026-10-19). **`src/tools/` is grouped into subdirectories by
concern, not flat** — the earlier version of this section listed a flat layout in which 12 of
17 paths no longer resolved.

```
src/
  server.rs          — CodeScoutServer (MCP ServerHandler), tool registry, request dispatch
  main.rs, lib.rs    — binary entry + library root
  agent/             — Agent, ActiveProject, project state, write locking, per-project config
  tools/
    mod.rs           — the module list; read this first, it is the authoritative index
    core/            — Tool trait, ToolContext (types.rs), guards.rs (worktree-write guards; `OutputGuard` lives in `tools/output.rs`),
                       RecoverableError, params.rs, path_strip.rs (PATH_KEYS/ROOT_KEYS
                       allowlist walker), write_ack.rs, param_alias.rs,
                       response_fit.rs, guide_emit.rs, cap_probe.rs
    symbol/          — symbols.rs, references.rs, edit_code.rs, symbol_at.rs,
                       call_edges/, list_overview.rs, display.rs,
                       callers_check.rs, references_page.rs, scan_budget.rs
    semantic/        — semantic_search.rs, index.rs
    markdown/        — read_markdown.rs, edit_markdown.rs, frontmatter.rs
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
                       worktree.rs, scope.rs,
                       doctor/ (scope.rs)
                       (also present, not previously listed: librarian.rs, status.rs)
    augmentation_sidecar.rs, classify.rs, filter.rs, freshness.rs, frontmatter.rs,
    ids.rs, statements.rs, workspace.rs, preview/, prompts/,
    adapter.rs (`adapters_for` wraps the tools as the registered `doc` and `librarian`),
    advertised.rs (which `doc` actions `tools/list` shows; the rest stay callable by name),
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
```

**Do not navigate from this listing — navigate with `symbols`.** A directory tree in prose
is a dated snapshot, and this one had rotted through a whole reorganisation without anything
failing. `src/tools/mod.rs` is the live index; `symbols(name=X)` finds a symbol wherever it
now lives. This section is here for orientation — which concern owns which subtree — not as
a path source.

## Tool Registry / Count

`CodeScoutServer::from_parts_with_env` (`src/server.rs`) builds the tool list. **14 core tools
are always registered** (`ReadFile`, `Tree`, `Grep`, `CreateFile`, `EditFile`, `RunCommand`,
`Symbols`, `References`, `SymbolAt`, `EditCode`, `Memory`, `SemanticSearch`
registered as `search_by_description`, `Workspace`, `GetGuide`). `Onboarding` and `Index` left the
registry on 2026-12-08 (`codescout onboard` and `codescout index` run them from the shell), `CallGraph`
left it on 2026-12-14 (`references` lists the call sites, `grep` confirms them), and
`ApproveWrite` left it on 2026-12-08 too (the `@ack_*` handle is the one way to write outside the
root); the structs still exist. **`doc` and `librarian` are in no project's MCP registry**: the door
(`codescout call doc|librarian '<json>'`) runs them, and the server keeps the `doc` adapter from
`crate::tools::librarian_adapter::adapters_for(lib_ctx)` in the `Agent` slot (`set_box_doc`) for the
`memory` box route. Two more are
runtime-conditional and NOT part of the baseline count: `peer` (Unix-only, opt-in via
`CODESCOUT_PEER_ENABLED` or `[peer] enabled = true` in `project.toml`) and the debug-only
`__probe_description_cap__` (`CODESCOUT_PROBE=1`). Re-verified 2026-12-14 against
`from_parts_with_env` in `src/server.rs` (`Library` is no longer in the core `vec!`, and E8-4 removed
`ToolContext.catalog` and the startup open of `catalog.db`).

A 2026-09-02 "tool-surface collapse" retired several call forms that must never reappear in a
prompt surface: `find_symbol`, `list_symbols`, `replace_symbol`, `insert_code`, `rename_symbol`,
`search_pattern`, `read_markdown`, `edit_markdown`, `artifact_augment`, `artifact_event`,
`artifact_refresh`, and the tool name `artifact` **when written as a call form with an opening
paren** — the bare noun is still correct prose, which is why the canonical list carries that one
entry with its paren attached. Canonical list: `RETIRED_CALLS`, `src/prompts/retired_names.rs`.

Do not "improve" the sentence above by writing the paren form literally. `reader_docs_contain_no_retired_call_forms`
scans `.codescout/` and cannot tell a mention from an invocation claim, so naming the retired
form exactly is what trips it — writing it without the paren is the documented escape.

## Key Abstractions

- **`CodeScoutServer`** (`server.rs`) — MCP `ServerHandler` impl; owns the tool registry;
  all `CallToolRequest`s flow through `call_tool_inner()` into `dispatch_tool_call()` (`src/server.rs`)
- **`Tool` trait** (`tools/core/types.rs`) **+ `ToolContext`** (`tools/core/types.rs`) —
  every tool implements `call()`; `call_content()` is the MCP entry point (handles output
  buffer routing, and — since the 2026-08-09 field-aware-path-strip work — the
  `PATH_KEYS`/`ROOT_KEYS` allowlist walk over the typed `Value`, strictly before
  buffering/formatting)
- **`Agent` / `ActiveProject`** (`agent/mod.rs`) — project state (config, memory, write lock);
  tools access it via `with_project(|p| ...)` (`agent/mod.rs`); `with_project_at` /
  `with_project_at_mut` are the workspace-override variants
- **`OutputGuard`** (`tools/output.rs`) — enforces two-mode progressive disclosure:
  Exploring (compact, capped at 200 items) / Focused (full detail, paginated)
- **`RecoverableError`** — maps to `isError: false`; prevents sibling parallel tool call abort;
  all other errors map to `isError: true`
- **`WriteGuard`** (`agent/write_guard.rs`) — cross-process file lock for writes; names the
  current holder (path, elapsed hold time) on contention rather than a bare "someone holds it"

## Data Flow: MCP Tool Call

1. `ServerHandler::call_tool()` receives `CallToolRequest`, then calls `call_tool_inner()`
   (`src/server.rs`), which wraps `dispatch_tool_call()` and gives any call that exited before
   the usage recorder its own row
2. `dispatch_tool_call()` parses the JSON input, resolves the tool by name (unknown name = protocol
   error), validates any `workspace=` pin, then runs the access gate (`check_tool_access`)
3. Builds `ToolContext` (Agent, `Arc<dyn LspProvider>`, output buffer, progress reporter)
4. Acquires write guard if mutating
5. Calls `tool.call_content()` → `tool.call()`, then the `PATH_KEYS`/`ROOT_KEYS` allowlist
   walk over the result `Value` (`src/tools/core/path_strip.rs`), then buffer routing —
   every downstream consumer sees already-relative values
6. Success → `CallToolResult::success`; Error → `route_tool_error()`:
   - `RecoverableError` → `isError: false` with structured JSON guidance
   - Other errors → `isError: true`
7. Post-process: append the once-per-activation `[codescout] paths are relative to <root>`
   banner (no text rewriting any more — that moved to step 5), log duration

## Prompt Surfaces

Four surfaces exist; three editable via `src/prompts/source.md` + `builders.rs`, and a fourth
generated-and-committed file. `source.md` holds two `@surface` blocks (`server_instructions`,
`onboarding_prompt`); each block is a run of `@seg` segments, and `build.rs` assembles every
segmented prompt file at build time (a `<!-- @box -->` body takes its text from a box file, the `@seg` lines
are removed); the crate reads only the assembled files, through `assembled!`:
- **`server_instructions`** slice — injected at every MCP session start; no cache, no version bump needed
- **`onboarding_prompt`** slice — returned by the `Onboarding` tool for one project (run from the shell as `codescout onboard`; it is not in the MCP registry): the agent writes two memories (`development-commands`, `gotchas`), asks the user, commits the `.gitignore` change; no version, no stored copy
- **`build_system_prompt_draft()`** in `builders.rs` — draft of the workspace flow's system prompt
- **`.codescout/system-prompt.md`** — tracked in git, generated once by `Onboarding` (workspace
  flow: `src/prompts/workspace_onboarding_prompt.md`), injected into every codescout session in
  this repo at project activation. Sweep it whenever the other three are swept.

Tests `server::tests::prompt_surfaces_reference_only_real_tools`,
`prompts::tests::claude_md_contains_no_deprecated_tool_names`, and
`prompts::tests::claude_md_gate_lists_its_four_commands_in_the_load_bearing_order` catch stale
tool names / a moved gate sentence across these surfaces at build time.
