---
kind: entry
status: open
title: 'MCP v2: does the Rust SDK ship tasks and extensions, and does Claude Code send a progress token (open since 2026-08-15)'
created: 2026-12-14
entry_kind: residual
log:
- '2026-12-14 open created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
source: memory topic claude-code-mcp-env
status_since: 2026-12-14
---

Copied on 2026-12-14 from the memory topic `claude-code-mcp-env` (section "MCP v2 / the 2026-07-28 spec", written 2026-08-15, re-verified for the code facts on 2026-11-27) when that topic was split. Two questions were open then. **Neither was re-checked against the Rust SDK or the client; both are still open as far as this repository records.**

1. **Does the Rust SDK ship the stateless, extensions and tasks parts of the MCP 2026-07-28 specification, and at what version?** Claude Code speaks MCP v2 (inferred from the 2.1.233 fix "MCP v2 connections endlessly reopening the subscriptions/listen stream"); codescout does not. `get_info` in `src/server.rs` builds `ServerCapabilities` with `enable_tools`, `enable_tool_list_changed` and `enable_resources` and no `extensions` block; checked again on 2026-12-14. `Cargo.toml` declares `rmcp = "1.3"`, a caret requirement, and `Cargo.lock` holds 1.3.0 on 2026-12-14. This answer gates any adoption of tasks.
2. **Does Claude Code send `_meta.progressToken` on a tool call?** `call_tool` in `src/server.rs` reads it with `get_progress_token()` and logs nothing either way. The `.codescout/diagnostic-*.log` files are tracing output, not raw JSON-RPC, so their zero hits prove nothing about the client. The settling test: one temporary `tracing::info!` on that branch, one rebuild, one call.

The archived text is the entry `claude-code-stdio-mcp-mcp-v2-the-2026-07-28-spec-cc` in `knowledge/reference`, closed `dropped`.
