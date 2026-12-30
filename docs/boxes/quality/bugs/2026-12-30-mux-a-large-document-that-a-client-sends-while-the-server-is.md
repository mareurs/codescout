---
kind: entry
status: open
title: 'mux: a large document that a client sends while the server is busy can freeze the server for every session'
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:277c7017-e194-4264-aba3-01acaa359b8c'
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
