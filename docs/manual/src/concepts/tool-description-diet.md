
# Tool Description Diet & Tool Guide Resource

Keeps every tool's MCP description at ≤ 300 characters and exposes long-form
usage notes on demand via the `doc://codescout-tool-guide` resource.

## Motivation

Claude Code 2.1.328 defers MCP tools: its first request lists only their names,
and `ToolSearch` loads a tool's description and schema on demand (measured
2026-11-19, see `docs/research/2026-11-19-claude-code-tool-schema-wire-measurements.md`).
After a tool loads, its bytes travel in later requests. Bloated descriptions waste
context tokens with prose that is only occasionally useful. This feature separates
*what the tool does* (short, always paid) from *how to use it well* (long, paid
only when the agent asks).

## Tool::long_docs()

A new optional method on the `Tool` trait:

```rust
fn long_docs(&self) -> Option<&str> { None }
```

Tools with long documentation override it. Currently populated for six tools:
`edit_file`, `memory`, `run_command`, `semantic_search`, `symbol_at` and
`symbols`.

## doc://codescout-tool-guide

A generated MCP resource that renders each registered tool's `long_docs()` (or
falls back to its short `description()`) into a single Markdown page.

Fetch it with:

```
resources/read doc://codescout-tool-guide
```

The guide is re-generated on every `workspace(action: activate)` call so it always reflects
the current tool set.

## Guard test

`every_tool_description_is_under_its_cap` in `src/server.rs` asserts that every
registered tool's description is within `Tool::description_cap()`, counted in
characters. The default cap is 300. Only `doc` and `librarian` raise it, and
`only_the_two_dispatchers_raise_the_description_cap` pins that set. The test fails
the test run if a tool exceeds its cap.
