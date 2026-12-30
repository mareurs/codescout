---
kind: entry
status: open
title: 'mux: a client that does not read freezes the server for every session, and the cap and SIGTERM do nothing'
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:277c7017-e194-4264-aba3-01acaa359b8c'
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
