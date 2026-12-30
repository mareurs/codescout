---
kind: entry
status: fixed
title: 'mux: a client that does not read freezes the server for every session, and the cap and SIGTERM do nothing'
closed: 2026-12-30
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:277c7017-e194-4264-aba3-01acaa359b8c'
- '2026-12-30 open -> landed codescout:277c7017-e194-4264-aba3-01acaa359b8c'
- '2026-12-30 landed -> fixed codescout:277c7017-e194-4264-aba3-01acaa359b8c'
severity: med
status_since: 2026-12-30
---

## Summary

The event loop of the mux writes to its clients itself and without a time limit. When one client stops reading (a stopped process, for example) and its socket is full, the loop waits for it. No other client gets an answer, the 10 s watchdog does not run (idle timeout, memory, cap), and `SIGTERM` is not handled. The mux goes on only when that client reads or closes.

## Reproduction

Measured on 2026-12-30 with the installed `c04c5097f`, a fake language server that sends 8 notifications of 1 MB, and a cap of 1 with two muxes:

- client reads: the surplus mux ended within 35 s;
- client does not read: the surplus mux ran on after 35 s and after `SIGTERM` + 8 s, and ended after the client closed its socket.

Not seen in real use.

## Fix provenance

- **SHA:** `531dcb61a995386608215864e0b6cc341dd61d11` (`experiments`)
- **patch-id:** `54e83f4ab2f60cdb46683199b25731e8005425e3`
- **SHA:** `ca2ec1c20ee92d276e75d5ee16fd7976bea9f3c9` (`experiments`)
- **patch-id:** `627f9cbc41936d7a0ce36714fa4f1d563c48ac7d`

## Closed

The event loop gives a client 10 s to take a message, then hangs up on it (`send_to_client` in `src/lsp/mux/process.rs`). The reproduction repeated with the fixed binary: the surplus mux ends within 35 s also when its client does not read. Works after the next install.
