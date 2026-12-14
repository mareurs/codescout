---
kind: entry
status: current
title: Every MCP client reads the tool descriptions and schemas, on every tools/list request
anchors:
- src/server.rs#CodeScoutServer/advertised_mcp_tools sha256:dadd9bdd192d42cab8f91dd841aa41a9d6b144a6a7633effdd5c0582a21d9f6d
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: every MCP client, on every request
ships: all
status_since: 2026-12-13
---

**When:** on every `tools/list` request of every session: `list_tools` (`src/server.rs`) returns what `advertised_mcp_tools` builds (`src/server.rs`). A client that loads every tool keeps the list in the cached prefix and re-reads it at cache-read rates on each request, the one surface with a cost on every request (`src/prompts/README.md` § The tool-surface budget). A client with deferred tool loading, such as Claude Code, may send the tool names only until a tool is fetched; the server marks `search_by_description` with `anthropic/alwaysLoad`.
**Fed by:** each tool's own `name`, `description` and `input_schema`, written in the file of that tool (`src/tools/`); the availability filter (`t.availability(caps)`), the `workspace` pin parameter that `inject_workspace_param` adds to a pinnable tool, the annotations, and for `search_by_description` the `anthropic/alwaysLoad` meta (`src/server.rs`).
**Holds / Must not hold:** holds what each tool does and how to call it, in the description and in every parameter description. Must not exceed `TOOL_SURFACE_CHAR_BUDGET` (`src/server.rs`, enforced by `tool_surface_under_budget`): the budget is on the sum of the payload, not on each item, so growth in a schema counts. Must not name a tool or a parameter that the server does not serve. One entry covers all tools; the per-tool map is `cargo test --lib tool_surface_report_lengths -- --nocapture`.
