---
kind: entry
status: fixed
title: 'mux: a large document that a client sends while the server is busy can freeze the server for every session'
closed: 2026-12-30
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:277c7017-e194-4264-aba3-01acaa359b8c'
- '2026-12-30 open -> landed codescout:277c7017-e194-4264-aba3-01acaa359b8c'
- '2026-12-30 landed -> fixed codescout:277c7017-e194-4264-aba3-01acaa359b8c'
severity: high
status_since: 2026-12-30
---

## Summary

The event loop of the mux is the only reader of the server's stdout, and it also waits to write to the server's stdin (the answer to a request of the server, such as `client/registerCapability`). A client that sends a large document fills the stdin pipe and holds the writer. When the server then sends a request and more output than a pipe holds, the mux waits for the server and the server waits for the mux, for ever. The idle timeout, the memory watchdog, the cap and `SIGTERM` do nothing then. No client has to be at fault.

## Reproduction

Measured on 2026-12-30 with the installed `c04c5097f` and a fake language server that is busy for 1 s, sends a request, then 1 MB:

- `didChange` of 1 kB: the answer came after 1.1 s, and `SIGTERM` ended the mux;
- `didChange` of 1 MB: no answer in 15 s, and the mux ran on 8 s after `SIGTERM`.

A reviewer (a subagent) reports the same freeze with real `rust-analyzer`, all clients reading, 30 `documentSymbol` and 30 `didChange` of a file with 3000 functions. How often it happens in real use is not known.

Found in the review of the fix of [[2026-12-30-mux-a-client-that-does-not-read-freezes-the-server-for-every]].

## Fix provenance

- **SHA:** `ca2ec1c20ee92d276e75d5ee16fd7976bea9f3c9` (`experiments`)
- **patch-id:** `627f9cbc41936d7a0ce36714fa4f1d563c48ac7d`

## Closed

The event loop hands its messages for the server to a task (`send_to_server_later` in `src/lsp/mux/process.rs`) and goes on reading. The reproduction repeated with the fixed binary: the 1 MB document gets its answer after 1.1 s. The review ran real `rust-analyzer`, three times each: 1 of 30 answers and `SIGTERM` ignored before, 30 of 30 within 8 s and `SIGTERM` obeyed after. Works after the next install.
