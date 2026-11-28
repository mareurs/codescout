---
kind: entry
status: fixed
title: The stdio server exits when a client sends server/discover before initialize
anchors:
- src/server.rs#guard_stdio sha256:eab0893fc536379ea5406277d941df8faacbd15f4730c33401cef92a8211becf
- src/server.rs#classify_line sha256:2f769b990bd7469969ff70efb24acea13aec15f3b6f69b5c69dfc1a71b203a91
closed: 2026-11-28
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 landed created codescout:dd0aca48-fb0c-489c-89b8-42399b67f3c0'
- '2026-11-28 landed confirmed codescout:dd0aca48-fb0c-489c-89b8-42399b67f3c0'
- '2026-11-28 landed -> fixed codescout:dd0aca48-fb0c-489c-89b8-42399b67f3c0'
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

Two commits on `experiments`:

- `6674d0391` (patch-id `47783c33925e`) answers a pre-initialize `server/discover` request with `-32601`.
- `7b9c5948e` (patch-id `4a049ace430c`) replaces it with `guard_stdio` and `classify_line` in `src/server.rs`. The guard sits between stdin and rmcp for the whole session. A line that is not JSON gets `-32700` with id `null`. JSON that is not a message gets `-32600`. `server/discover` gets `-32601` with the request id, and its notification form is dropped. Every other line goes to rmcp unchanged. One writer task owns stdout, so a reply never lands inside an rmcp message. The normal exit path waits up to 2 seconds for the writer.

## Tests added

`src/server.rs` `mod stdio_guard_tests`: 13 tests. Eight cover `classify_line` (parse error, invalid request, id handling, `server/discover`, forwarding). Five cover `guard_stdio` with in-memory pipes (probe before `initialize`, a bad line between good lines, output ordering, end of input, a 200 000-byte message). The real binary was also probed before and after the fix: before the fix a bad line before or after `initialize` ended the session, with no `ping` reply; after it, each case gets its error and `ping` still works.

## Resume

Closed `fixed` on 2026-11-28 after the user's real Copilot CLI run (see Closed). Nothing is left in this entry except what sits in other entries:

- A `tools/call` with bad params gets `-32601`, not `-32602`: `2026-11-28-a-tools-call-with-bad-params-gets-32601-with-the-message`.
- The same discovery failure is reported from a Windows host in `docs/issues/2026-11-28-stdio-server-exits-on-pre-initialize-server-discover-copilot-cli-host.md` on branch `bug/copilot-cli-handshake-and-migration-frictions`. That file is still `open`. Its owner should close it against this entry.

Gate on `6674d0391` and `7b9c5948e`: fmt and clippy green. Red in tests that this change does not touch: `test_the_template_names_the_four_evidence_labels`, `every_sidecar_prompt_append_entry_call_is_one_the_code_accepts`, `every_taxonomy_append_entry_recipe_is_one_the_code_accepts`, `session_log_template_citations_never_bind_to_a_foreign_repos_namesakes`. They read other sessions' docs files; I attributed them by reading, not by a clean `HEAD` run.

## Fix provenance

- **SHA:** `6674d03915cf2847cc9230b9efb7e34d3e8041c7` (`experiments`)
- **patch-id:** `47783c33925e881d300c7299badb4d37bc7ef93d`
- **SHA:** `7b9c5948efb51ae13bb8331d1a79b33e2d4128b5` (`experiments`)
- **patch-id:** `4a049ace430c7eb82abb80a99779bde9f81e2d2c`

## Closed

Verified by the user on 2026-11-28 with a real Copilot CLI run against the rebuilt binary: the codescout tools connect. The user's report is the evidence; I did not run Copilot myself. Tests: `src/server.rs` `mod stdio_guard_tests` (13), and the built binary probed before and after the fix. Fix commits: 6674d0391 and 7b9c5948e (see Fix provenance).
