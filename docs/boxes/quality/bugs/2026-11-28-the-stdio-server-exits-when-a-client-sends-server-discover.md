---
kind: entry
status: landed
title: The stdio server exits when a client sends server/discover before initialize
anchors:
- src/server.rs#reject_pre_init_discovery sha256:1f3ce90c44671e4a3c88d08d8a1d667bea35385a7fe01baef17ed95fcf6b8fda
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 landed created codescout:dd0aca48-fb0c-489c-89b8-42399b67f3c0'
status_since: 2026-11-28
---

## Summary
A client that sends `server/discover` before `initialize` ends the stdio server. Copilot CLI does not retry, so it gets no codescout tools. The Claude client retries in legacy mode, which hid the bug there. Related, same trigger: `docs/issues/2026-11-04-claude-mcp-discovery-retry-reuses-container-name.md`.

## Symptom
rmcp logs `expect initialized request, but received ... server/discover`. The process exits with the transport closed. `docs/issues/2026-11-07-differential-oracle-native-startup-exit.md` holds the same line from the pinned legacy native server.

## Reproduction
`git rev-parse HEAD` before the fix: `959c3eeda`. Send `{"jsonrpc":"2.0","id":"p","method":"server/discover"}` and then an `initialize` request to `codescout start --transport stdio`. The server closes after the first line and answers nothing.

## Root cause
`rmcp-1.3.0` `serve_server_with_ct_inner` expects a `ClientRequest` as the first message. `server/discover` is not one, so the codec returns a decode error (`transport/async_rw.rs`, `try_parse_with_compatibility`). `AsyncRwTransport::receive()` turns that error into `None`. rmcp reads `None` as a closed stream. After `initialize`, rmcp answers an unknown method with `-32601` and keeps the connection (measured with `foo/bar` and a later `ping`).

## Evidence
Built binary, one connection, after the fix: `server/discover` got `{"jsonrpc":"2.0","id":"server-discover-probe-1","error":{"code":-32601,"message":"Method not found"}}`. Then `initialize` and `ping` both succeeded. MCP 2025-11-25 lifecycle does not define `server/discover`; JSON-RPC 2.0 defines `-32601` for a missing method and requires the request id in the error.

## Fix
Commit `6674d0391` (experiments), patch-id `47783c33925e`. `reject_pre_init_discovery` in `src/server.rs` reads stdin lines before rmcp, replies `-32601` with the request id to each `server/discover` request, gives a notification no reply, and passes the first other line to rmcp unchanged.

## Tests added
`src/server.rs` `mod pre_init_discovery_tests`: six tests (string and numeric id, repeated probes, notification, other first lines, end of input).

## Resume
Verify with a real Copilot CLI run against a rebuilt binary (`cargo rb`, then `/mcp`), then set `fixed` with `codescout box bugs provenance`. Not established: what the server does with a malformed JSON line before or after `initialize` (the spec asks for `-32700` or `-32600` with a null id).
