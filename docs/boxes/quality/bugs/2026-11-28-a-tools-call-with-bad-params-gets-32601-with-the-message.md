---
kind: entry
status: fixed
title: A tools/call with bad params gets -32601 with the message tools/call, not -32602
anchors:
- src/server.rs#guard_stdio sha256:eab0893fc536379ea5406277d941df8faacbd15f4730c33401cef92a8211becf
closed: 2026-11-28
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:dd0aca48-fb0c-489c-89b8-42399b67f3c0'
- '2026-11-28 open -> landed codescout:dd0aca48-fb0c-489c-89b8-42399b67f3c0'
- '2026-11-28 landed -> fixed codescout:dd0aca48-fb0c-489c-89b8-42399b67f3c0'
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

Read in rmcp 1.3.0, one probe to confirm. `ClientRequest` is built by the `ts_union!` macro (`model.rs`) as a `#[serde(untagged)]` enum, and `CustomRequest` is its last variant. A `tools/call` whose params do not decode fails `CallToolRequest`, and serde then tries the next variants and ends at `CustomRequest`, which takes any method name with any params. `ServerHandler::on_custom_request` (`handler/server.rs`) returns `ErrorCode::METHOD_NOT_FOUND` with the method name as the message, and codescout does not override it (`grep CustomRequest src/server.rs` finds nothing). So a bad-params call to a known method reads as an unknown method. Not verified: that every known method behaves the same way (only `tools/call` with `params: {}` was probed). The `classify_line` guard cannot see this case, because the JSON is a valid request.

## Evidence
One probe on the built binary, 2026-11-28. The same message is `foo/bar` for an unknown method (`-32601`, message `foo/bar`), so the reply may come from one fallback for any request that does not decode.

## Fix

Commit `72a55b18a` (patch-id `f81ceb4ee506`) on `experiments`. `CodeScoutServer` overrides `on_custom_request` in `src/server.rs`. `custom_request_error` answers `-32602 Invalid params for <method>` for the five methods that `get_info` advertises (`tools/call`, `tools/list`, `resources/list`, `resources/templates/list`, `resources/read`) and keeps rmcp's `-32601` with the method name for any other method. The list is a hand-written const, `ADVERTISED_MCP_METHODS`; it must change if codescout starts to advertise prompts.

## Tests added

`src/server.rs` `mod stdio_guard_tests`: `an_advertised_method_with_bad_params_gets_invalid_params` and `any_other_method_gets_method_not_found_with_its_name`. They test `custom_request_error`, not the decode fallback itself. The fallback was checked on the built binary: before the fix `tools/call` with `params: {}`, a numeric `name` or no params, and `resources/read` without `uri` got `-32601`; after it they get `-32602`, and `prompts/get` and `foo/bar` keep `-32601`. `tools/list` with a numeric `cursor` was never affected: it returns the tool list.

## Resume

Closed `fixed` on 2026-11-28. Not covered: `tools/list` and `resources/list` with params that rmcp rejects, which I did not find a shape for (a numeric `cursor` is accepted).

## Fix provenance

- **SHA:** `72a55b18aca1f98697a9db3c2c8ec28d9754081d` (`experiments`)
- **patch-id:** `f81ceb4ee506aed916c3e169ffb403a59b4b99a6`

## Closed

Fixed by on_custom_request and custom_request_error in src/server.rs. Verified on the built binary on 2026-11-28: tools/call with params {}, a numeric name or no params, and resources/read without uri each get -32602 "Invalid params for <method>"; prompts/get (not advertised) and foo/bar keep -32601 with the method name; ping still works after each. Tests: stdio_guard_tests an_advertised_method_with_bad_params_gets_invalid_params and any_other_method_gets_method_not_found_with_its_name.
