# Rust LSP multiplexer
## What it does

When two `codescout` instances open the same Rust project, they now share a
single `rust-analyzer` process via the existing LSP multiplexer (first used
for `kotlin-lsp`). This eliminates the stale-hover / stale-goto bug that
appeared after a write in instance A was not reflected in instance B.

## Footprint

- One `rust-analyzer` per `(project-root)` across all `codescout` instances
  on the machine.
- Idle-shutdown after 180 seconds with no connected clients.
- Memory saved: one full `rust-analyzer` (2–4 GB on a medium Cargo
  workspace) per extra `codescout` instance.

## Cap on the servers of the machine

Each project root and each linked worktree has its own `rust-analyzer`, and one can hold 4 to 8 GB.
So codescout keeps at most one server for each 16 GiB of RAM, and always allows two.

- A new server at the cap stops the one that was unused for longest. The session that used it gets a
  new server at its next call, after a cold start.
- A server used in the last 2 minutes is never stopped. If all are in use, the new one starts too.
- The warm-up at session start is skipped at the cap.

`CODESCOUT_LSP_MAX_RUST_SERVERS=<n>` sets another cap, and `0` turns it off. Without the setting there
is a cap on Linux only. Servers with `mux = false` are not counted.

## Opt out

Add to `.codescout/project.toml`:

```toml
[lsp.rust]
mux = false
```

Then `/mcp` restart. Codescout will fall back to spawning a dedicated
`rust-analyzer` per instance, as before.

## Known limits

- Unix only (the mux is `#[cfg(unix)]`).
- `rust-analyzer` must be on `PATH`.
- If two clients connect before `rust-analyzer` completes initialization,
  the second client waits on a 5-retry / 1-second backoff. No-op
  behaviourally; you may see a brief startup delay under heavy
  concurrency.
