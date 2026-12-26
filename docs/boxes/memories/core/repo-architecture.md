---
kind: entry
status: in-force
title: Repo architecture
anchors:
- src/server.rs#CodeScoutServer/from_parts_with_env sha256:493923e7682ab5fa83757e27218393f3e26e31852c898cd90123ae376d91fd09
- src/server.rs#CodeScoutServer/call_tool_inner sha256:159bb274ac78cd88650669df5bcd4a750f0d29ccd0d67cc324600cb9c32b7e42
- src/server.rs#CodeScoutServer/dispatch_tool_call sha256:2c15aee38fc1682111f43992328743b862b1013038bea1f5affe65b12ee1b2bd
- src/server.rs#route_tool_error sha256:0e900d9fb7ae96067ba2a595cb74b0eb094bf18a67c666fe48610437b8b6ddd9
- src/tools/mod.rs sha256:7f6adf0140aeb3cf7e9298d661b190c545eba961be19b28c38500ba592fb7313
- src/tools/core/types.rs#Tool sha256:c8dc3910a286c2d9326cabbf5cfb85b06e99eaf8d6938546bf870e517a0fc866
- src/tools/core/types.rs#ToolContext sha256:026193785d01fc0b32afa2e32778b7caeb3484b119980064b4e7c0a41419df97
- src/tools/core/path_strip.rs sha256:ad4f20f617a046afb998298ac8948d7c796a4a4d5e187776397e438d5dba9a5d
- src/tools/output.rs sha256:6630f22cab5214e5dd95d9a7e23eb6c13af3525b3ff9f7f3db49e7fd62cadf67
- src/agent/mod.rs#ActiveProject sha256:59bd54a5ca0f476b15d04edd17ece8656dc86579baf38b975508c3b83af7c464
- src/agent/write_guard.rs sha256:2f72f4e468c61d9c5fabb7e081e14f656ba8aa638e2c44f69c4185613c12a5a2
- src/librarian/derived/build_lock.rs#VectorsLock sha256:34a19bd819086237b6853ba2a92433499b22ea51d35988e63262eaa94e6fbc80
- src/prompts/source.md sha256:6dd901b115a49b62f0dda697d475806f2ebf98d28bbc37789863f75fbb72b41b
- src/prompts/retired_names.rs sha256:3e56cad8f6c2a7a0b695456b75a1fa9a567287abbdde0441cc33b26a05a11e1b
- src/prompts/workspace_onboarding_prompt.md sha256:58345da0fe64c497b08e98389e055a80daa673d790305686175eb8878440aef7
created: 2026-12-21
entry_kind: memory
log:
- '2026-12-21 in-force created codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-23 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-25 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-26 in-force confirmed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
revisit_by: 2027-03-21
status_since: 2026-12-26
---

## Module Structure (src/)

Orientation only: `src/tools/mod.rs` is the live index of the tools, and `symbols(name=X)` finds a symbol wherever it now lives. The directory tree by concern, checked path by path on 2026-12-14: `codescout box knowledge/reference show module-structure-of-src-which-concern-owns-which-subtree`. `RecoverableError` is defined in `src/error.rs`.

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
`__probe_description_cap__` (`CODESCOUT_PROBE=1`). Re-verified 2026-12-26 against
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

- **Launcher** (`src/launcher/`, the server side in `src/server/swap.rs`) — on Unix, when `rb.sh` left a release marker, `codescout start` over stdio is a small parent that runs the server as its child, puts a new release in its place and starts it again after a crash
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
  current holder (path, elapsed hold time) on contention rather than a bare "someone holds it".
  `librarian(action="reindex")` does not take it: it holds the single-flight `VectorsLock`
  (`librarian/derived/build_lock.rs`), so an embed run never blocks a write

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

To edit a segment whose body is `<!-- @box -->`, edit its text file,
`docs/boxes/context-engineering/composition/files/<entry-key>/<segment>.md`, then `reaffirm` its
fragment in `context-engineering/composition`. Three reference guides (`iron-laws-detail.md`,
`librarian-runtime.md`, `scripting.md`) have no delivered surface and keep their text in source.
A reader of the raw prompt files sees only markers for a moved segment: read the assembled text
(`assembled!` in Rust, `read_guide` in `scripts/probe_guide_section_use.py`).

## Reaffirmed

2026-12-26: Checked against 8b8bec805: 14 core tools, call flow, four prompt surfaces. Added: `VectorsLock`. Anchors name symbols, not whole files.
