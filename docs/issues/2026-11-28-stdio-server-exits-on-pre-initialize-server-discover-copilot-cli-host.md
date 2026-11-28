---
kind: bug
status: open
title: 'BUG: stdio server exits on a client''s pre-initialize `server/discover` request; the VS Code Copilot CLI agent host never connects'
owners:
- marius
tags:
- cluster/unclassified
opened: 2026-11-28
severity: medium
unverified: root cause read from the log and from the call site, not confirmed by a piped-stdio reproduction; the proposed fix is not built.
---

## Summary

When the VS Code Copilot CLI agent host (`provider: copilotcli`) starts codescout over stdio, it sends a `server/discover` request before `initialize`. rmcp rejects it (`expect initialized request`), codescout exits with code 1, and the host marks the server `error` and does not fall back to a legacy handshake. In that chat session the codescout tools are absent. The same binary and the same `.vscode/mcp.json` work in a workspace whose chat uses the extension-host MCP client.

## Symptom

```
[error] [Copilot:<session-id>] MCP server 'codescout' failed (error): MCP server process exited before completing the MCP initialize handshake (exit code 1); last stderr: Error: MCP server error: expect initialized request, but received: Some(Request(JsonRpcRequest { jsonrpc: JsonRpcVersion2_0, id: Number(0), request: CustomRequest(CustomRequest { method: "server/discover", params: Some(Object {}), extensions: Extensions }) }))
```

Source: `%APPDATA%\Code\logs\<run>\agenthost.log`, four occurrences in one afternoon; every manual restart from the UI failed the same way. The server logs `codescout MCP server ready (stdio)` before the failure.

## Reproduction

1. Open a folder in VS Code whose `.vscode/mcp.json` launches `codescout.exe start --project ${workspaceFolder}` over stdio.
2. Start a Copilot CLI (agent host) chat session in that folder.
3. Read `agenthost.log`: the codescout server fails as above.

## Environment

codescout 0.15.0, VS Code 1.148.0 (x64), Windows 10.0.26200. The agent host log lists `protocolVersions=[1.0.0, 0.10.0, 0.9.0]`.

## Root cause

Unconfirmed in code. The failing call is `server.serve((ResilientStdin::new(stdin), stdout))` in `run_with_tool_selection` (`src/server.rs`). rmcp's handshake accepts only `initialize` as the first message, so any other first request ends the process. Related: the Claude client also sends `server/discover` first, then respawns the server in legacy mode; the Copilot CLI host shows no such respawn.

## Evidence

Same machine, same binary and command line: a workspace whose chat goes through the extension-host MCP client connects; a workspace whose session runs in the Copilot CLI agent host fails. The two `.vscode/mcp.json` files differ only in embedding environment variables, which are read after the handshake.

## Fix

Not done. Idea: in the stdio transport, answer an unknown pre-initialize request with a JSON-RPC `method not found` error (-32601) and keep waiting for `initialize`, instead of ending the process.

## Tests added

None.

## Resume

Reproduce with a piped stdio session that sends `{"jsonrpc":"2.0","id":0,"method":"server/discover","params":{}}` first and then `initialize`; confirm the process exits today, then decide where to absorb the request (a wrapper around `ResilientStdin`, or an rmcp handshake hook).
