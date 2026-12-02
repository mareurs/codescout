---
kind: entry
status: open
title: A dropped LSP request sends $/cancelRequest, and pyright then fails every later textDocument/references with 'this._token.cancel is not a function'
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:458e4448-efc9-4c6d-9ee5-778d08cf43f0'
status_since: 2026-12-01
anchors:
- src/lsp/client.rs#InFlightRequest sha256:457480643c1b89e8b3f3941c98ef3885f866148e0a11e679c39878ee3b513a87
---

## Summary

After one `$/cancelRequest` for a `textDocument/references` request, pyright answers every later `references` request with an internal error until the server restarts. Every Python user of `references` and of the `uses` count of `symbols` is affected. The single-file `symbols` overview cuts requests at its 2 s budget, which drops them, so one slow first call poisons the session.

## Symptom

`LSP error (code -32603): Request textDocument/references failed with message: this._token.cancel is not a function` from the `references` tool, 52 ms after a `symbols(path="scripts/measure/judge.py")` call. The overview then shows `uses counted for 0 of 146 symbols: the language server gave no answer for the others` in about 80 ms.

## Reproduction

HEAD `e49aa7f1f` plus later commits of other sessions (`git rev-parse HEAD` printed above in the session).

Through codescout: in a fresh server, call `symbols(path="scripts/measure/judge.py")` (first call: 26 to 36 of 146 counted in 2.9 s), then `symbols` again (0 of 146 in 80 ms) or `references(symbol="_git", path="scripts/measure/judge.py")` (the error above). Reproduced in 4 of 4 fresh processes. Without the first `symbols` call, `references` answers (45 s cold, then 2 s, 0.45 s, 0.28 s).

Direct on pyright, no codescout (script `pyright_cancel.py` in the session scratchpad, a two-file project): `references` id 10, then `$/cancelRequest` for id 10, then `references` ids 11 and 12. With the cancel: id 10 `-32800 request cancelled`, ids 11 and 12 `-32603 ... this._token.cancel is not a function`. Without the cancel: 2 locations each.

## Root cause

Measured, not read: the cancel notification breaks pyright's request handling for later `references` requests. The sender is `InFlightRequest::drop` (`src/lsp/client.rs:481`), which sends `$/cancelRequest` for a dropped request. The `uses` pass drops requests at its deadline (`tokio::time::timeout_at` in `ask_row`, `src/tools/symbol/overview_uses.rs`). Any outer timeout or cancelled tool call drops requests the same way, so the hazard predates the `uses` pass; the pass makes it frequent. Not tested: other requests than `references` after a cancel, and other pyright versions (the one installed at `/usr/bin/pyright`).

## Evidence

The direct run above. The codescout run: `references 52 LSP error (code -32603): Request textDocument/references failed with message: this._token.cancel is not a function`.

## Fix

Partly done, commit `cd7a84e17`: the `uses` pass detaches a cut request (`tokio::spawn`, `timeout_at` on the handle) instead of dropping it, so the pass no longer sends a cancel. Still open: (1) the detached task reaches the 30 s timeout in `request_with_timeout` (`src/lsp/client.rs`, about line 1158), which sends `$/cancelRequest`; (2) every other drop path (an outer tool timeout, a cancelled tool call) still sends it; (3) nothing bounds or dedups detached work across calls. Not chosen yet: a per-server flag that suppresses `$/cancelRequest` for pyright, checked in `InFlightRequest::drop` and before the 30 s cancel; or a restart of the server after the error.

## Tests added

For the partial fix: `a_request_cut_at_the_budget_is_not_dropped_so_no_cancel_reaches_the_server` (mock counter `references_dropped_unfinished`). It cannot see the client-level cancel of path (1).

## Resume

Add the per-server flag. A failing test first, on the real `LspClient`: a mock server that errors on a request after a cancel, and a check that the next `references` call still answers.
