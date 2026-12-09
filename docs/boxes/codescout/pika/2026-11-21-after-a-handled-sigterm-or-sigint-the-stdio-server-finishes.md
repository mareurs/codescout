---
kind: entry
status: landed
title: After a handled SIGTERM or SIGINT the stdio server finishes its shutdown, but the process stays alive while the client holds stdin open
closed: 2026-11-21
created: 2026-11-21
entry_kind: friction
status_since: 2026-11-21
archived: 2026-11-28
---

### U-63 — After a handled SIGTERM or SIGINT the stdio server finishes its shutdown, but the process stays alive while the client holds stdin open

**Valid:** dated 2026-11-21

**When:** 2026-11-21, session `22ef6ed8`, found while testing [[codescout-pika:U-62]].

**Observed**, with a probe script against a real server whose stdin was a pipe held open (`u62_sigterm_probe_20261121.py`, session scratchpad): SIGTERM at +1 s. The server's `--diagnostic` log reads `service_exit reason="SIGTERM"`, `Shutting down LSP servers...`, `All LSP servers shut down`, all inside 1 ms. The process was still running 5 s later (and 40 s later in the end-to-end test). Two threads were left: one in `futex_wait`, one in `anon_pipe_read`. Before the signal there were about a dozen runtime threads, and `SigCgt` showed SIGHUP, SIGINT and SIGTERM caught. Closing stdin ends the process at once (exit 0 in 0.1 s).

**Inferred, not shown:** the runtime's drop waits for the blocked stdin read, which a blocking-pool thread cannot be cancelled out of. `eu-stack` was refused (`Operation not permitted`), so no stack was read.

**Link to the client log:** every connection log of Claude Code ends with `Sending SIGINT`, then `SIGINT failed, sending SIGTERM` about 0.1 s later, then `SIGTERM failed, sending SIGKILL` about 0.4 s later, including ordinary `/mcp` reconnects. That fits a server that does not exit on a signal while stdin is open. It is also what a slow but legitimate shutdown would look like at those short waits; which of the two holds is not shown.

**Cost:** a client that waits for a graceful exit (a service manager with a 90 s stop timeout, a harness with no SIGKILL escalation) waits the whole time. For Claude Code the server never ends by itself and is killed. The LSP shutdown runs before the hang, so language servers are not left behind by this path; that rests on the log line, not on a process listing. The [[codescout-pika:U-62]] end-to-end test waits for the marker in the slot, not for the exit, for this reason.

**Severity:** low for Claude Code, med for other clients.

**Status:** fixed in `3fe0d470e`. `main` builds the runtime itself and calls `shutdown_timeout(2 s)` after its body returns. Red first: `a_server_sent_sigterm_exits_while_its_client_still_holds_stdin_open` (`tests/server_exit_record.rs`, "did not exit within 10 s"). Real binary after: SIGTERM and SIGINT with stdin open exit 0 in about 2.1 s, which is the bound, each leaving its reason in the slot.

**Not changed:** Claude Code's ladder (SIGINT, SIGTERM about 0.1 s later, SIGKILL about 0.4 s after that) still ends in SIGKILL, because the server now leaves after about 2 s. A shorter bound would change that, at the price of cutting tasks that need the time. The fix helps clients that wait for a graceful exit.

**Not shown:** the cause by a stack (`eu-stack` was refused); it is inferred from the effect, the exit now happening at the bound. The default-features unit-test lane did not run when this was committed: a peer's uncommitted `src/usage/door.rs` and `db.rs` did not compile. The four end-to-end cases passed under default features on their own.
