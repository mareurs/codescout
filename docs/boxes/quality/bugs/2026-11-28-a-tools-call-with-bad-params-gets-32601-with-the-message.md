---
kind: entry
status: open
title: A tools/call with bad params gets -32601 with the message tools/call, not -32602
anchors:
- src/server.rs#guard_stdio sha256:eab0893fc536379ea5406277d941df8faacbd15f4730c33401cef92a8211becf
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:dd0aca48-fb0c-489c-89b8-42399b67f3c0'
status_since: 2026-11-28
---

## Summary
A `tools/call` request whose params do not parse gets `{"code":-32601,"message":"tools/call"}` from rmcp. JSON-RPC 2.0 gives `-32601` to a method that does not exist and `-32602` to invalid params. The method exists here, so a client cannot tell a bad call from an unsupported method. The connection stays open.

## Symptom
```
{"jsonrpc":"2.0","id":8,"error":{"code":-32601,"message":"tools/call"}}
```

## Reproduction
`git rev-parse HEAD`: `7b9c5948e`. Send `initialize`, `notifications/initialized`, then `{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{}}` to `codescout start --transport stdio`. A later `ping` still gets a reply.

## Root cause
Not established. Measured once, with `params: {}`. The code that builds this reply is in rmcp 1.3.0 and was not read for this entry. The `classify_line` guard cannot see it, because the JSON is a valid request.

## Evidence
One probe on the built binary, 2026-11-28. The same message is `foo/bar` for an unknown method (`-32601`, message `foo/bar`), so the reply may come from one fallback for any request that does not decode.

## Fix
Not done.

## Tests added
None.

## Resume
Read how rmcp 1.3.0 decodes a `tools/call` that fails to parse, and probe two more shapes (wrong type for `name`, missing `name`). Then decide whether codescout rewrites the code in the reply or reports it to rmcp.
