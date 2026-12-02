---
kind: entry
status: fixed
title: A dropped LSP request sends $/cancelRequest, and pyright then fails every later textDocument/references with 'this._token.cancel is not a function'
anchors:
- src/lsp/client.rs#InFlightRequest sha256:457480643c1b89e8b3f3941c98ef3885f866148e0a11e679c39878ee3b513a87
closed: 2026-12-02
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:458e4448-efc9-4c6d-9ee5-778d08cf43f0'
- '2026-12-02 open -> fixed codescout:458e4448-efc9-4c6d-9ee5-778d08cf43f0'
status_since: 2026-12-02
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

Fixed for pyright in two commits.

- `cd7a84e17`: the `uses` pass detaches a cut request (`tokio::spawn`, `timeout_at` on the handle) instead of dropping it.
- `5040b0faa`: `init_options::sends_cancel` is false for `pyright-langserver`. The client then sends no `$/cancelRequest` on either path that sent one: `InFlightRequest::drop` (covers an outer timeout and a cancelled tool call) and the 30 s timeout in `request_with_timeout`. The pending entry is still removed, and the reader ignores a late answer for an unknown id.

Measured on the final code with real pyright (`scripts/measure/judge.py`, 3 fresh processes per binary, four `symbols` calls then `references`): the binary of `e49aa7f1f` poisoned `references` in 3 of 3 processes; the binary of `5040b0faa` in 0 of 3, and its counts grew over the four calls (35–45, 37–45, 101–102, 117–121 of 146). Other servers keep the cancel. Not measured: whether another server breaks on a cancel in the same way.

Left over, not a poison: nothing bounds or dedups detached work across calls. Rust-analyzer showed no extra load from it in an interleaved A/B (see the horizon entry).

## Tests added

For `cd7a84e17`: `a_request_cut_at_the_budget_is_not_dropped_so_no_cancel_reaches_the_server` (mock counter `references_dropped_unfinished`). For `5040b0faa`, on the real `LspClient`: `a_dropped_request_sends_no_cancel_to_a_server_that_cannot_take_it`, `a_request_that_times_out_sends_no_cancel_to_a_server_that_cannot_take_it`, the control `a_request_that_times_out_still_sends_cancel_to_other_servers`, and `only_pyright_is_denied_the_cancel_request`. The first two were red before the change.

## Resume

Nothing for pyright. Open only if another server turns out to break on a cancel, or if detached work needs a bound.

## Closed

Fixed for pyright in cd7a84e17 and 5040b0faa; measured 3 of 3 processes poisoned before, 0 of 3 after.
