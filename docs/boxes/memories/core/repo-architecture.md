---
kind: entry
status: in-force
title: Repo architecture
anchors:
- src/tools/mod.rs sha256:7f6adf0140aeb3cf7e9298d661b190c545eba961be19b28c38500ba592fb7313
- src/lib.rs sha256:706183fae65ec7c347262dc8b64a91ad3629910ff7719ab89f47d86a68dd3c44
- src/server.rs sha256:0f9156cc33f8d6d73bf42afdbf6ed6331688110bf41a9c3127181aae3c461a1a
- src/prompts/mod.rs sha256:95e9a43bfe0da88df771361bf68060032bc93863969d70d4fe39d0e6443db239
- src/tools/core/path_strip.rs sha256:ad4f20f617a046afb998298ac8948d7c796a4a4d5e187776397e438d5dba9a5d
- src/prompts/source.md sha256:6dd901b115a49b62f0dda697d475806f2ebf98d28bbc37789863f75fbb72b41b
- '.codescout/system-prompt.md sha256:a92da99702f248dd76e62f4390e44958d6c39f7159487f19aeb9788081dfea9b'
- src/prompts/workspace_onboarding_prompt.md sha256:58345da0fe64c497b08e98389e055a80daa673d790305686175eb8878440aef7
- Cargo.toml sha256:e0510ff99b0d15ff975c64570a6c0831cb2df6fcc3f910be2bd96c0729a00858
- src/tools/core/types.rs sha256:e4d1140f67bbc83d811b5b0f629f8db533bf8850be55bd09408f2b18e26966f5
- src/tools/output.rs sha256:6630f22cab5214e5dd95d9a7e23eb6c13af3525b3ff9f7f3db49e7fd62cadf67
- src/agent/mod.rs sha256:c18dab824cdaa4f08648a3f87b9e348419589c363776c12e35fb6bae4ba83778
- src/lsp/ops.rs sha256:1eaae78f9a2ccb41ac95763bb6d4c08ebbe62ee9bc3a66a460c5790f831dcef4
- src/tools/output_buffer.rs sha256:35967c134d3b8a19ef7892debb95996ed943b49df785f936361b01ce6f281de9
- src/agent/write_guard.rs sha256:2f72f4e468c61d9c5fabb7e081e14f656ba8aa638e2c44f69c4185613c12a5a2
- src/util/path_security.rs sha256:0ff6c1f768bb8b174871192af846560ad6c403f8cea38c9f79bcc225f2a9f206
- CLAUDE.md sha256:e6cc951cd4d3d397f4017611fee0e68d66b390b5f1dde71cda0711b722947dc4
- src/tools/section_coverage.rs sha256:bed7385025dae418150bdd82a8e4bc1a71345e5e9a32dc3fefaae6f36bc598ab
- src/library/auto_register.rs sha256:9a9818a2c91ce9a16f175b9e9b667252da184bb8ae978b7c9c0e8a4a9ad29c56
- src/lsp/manager.rs sha256:b6f8676a9e3693b3c837ef8e778cf6041498c2fa9b84684f0df5f538888d2571
- src/memory/classify.rs sha256:d187d8a8cf382397b616ab8470b69bd2764f1d0700b4aece700edf7a109ecb9c
- src/tools/library.rs sha256:28fb04761b0a18bd7c266b7512b4fb62546ca54e31396b32f0fa9cccdfc9b9ac
created: 2026-12-21
entry_kind: memory
log:
- '2026-12-21 in-force created codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-23 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-25 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
revisit_by: 2027-03-21
status_since: 2026-12-25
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

To edit a segment whose body is `<!-- @box -->`, edit its text file,
`docs/boxes/context-engineering/composition/files/<entry-key>/<segment>.md`, then `reaffirm` its
fragment in `context-engineering/composition`. Three reference guides (`iron-laws-detail.md`,
`librarian-runtime.md`, `scripting.md`) have no delivered surface and keep their text in source.
A reader of the raw prompt files sees only markers for a moved segment: read the assembled text
(`assembled!` in Rust, `read_guide` in `scripts/probe_guide_section_use.py`).

## Reaffirmed

2026-12-21: Repointed moved memory-topic citations in CLAUDE.md, docs/RELEASE.md, and src/prompts/README.md to [[...]] box links; no rule or fact in this entry changed.

2026-12-23: Audited `src/server.rs` (`from_parts_with_env` 14 core tools + `PeerTool`/`ProbeTool`, `8249fff13`, `de6f615ee`, `ec3fc013c`), `src/prompts/mod.rs` (`2b196ea73`, `24c33dd32`), `src/tools/core/types.rs` (`1f18709ee`), `CLAUDE.md` and `.codescout/system-prompt.md` (`24c33dd32`): tool registry, dispatch flow, and prompt surfaces hold.

2026-12-24: Audited `b37058167` (`src/lsp/manager.rs`: direct fallback refusal prints full cause and scopes Kotlin lock advice to Kotlin only): `LspManager` abstraction and data flow in `repo-architecture` hold.

2026-12-24: Re-read after strengthening `the_openers_prefer_the_memories_box_and_keep_the_box_line_under_withholding` in `src/prompts/mod.rs` (93195b018); architecture invariants hold.

2026-12-25: Audited `src/prompts/mod.rs` (`421b16bee`), `src/tools/core/types.rs` (`849ee2ee7`, `3661a76ef`), and `src/util/path_security.rs` (`57d8ee798`: added `opening_dir` and `is_assignment` for half-made worktree `run_command` refusal). Tool registry, MCP call data flow, and prompt surface invariants hold unchanged.
