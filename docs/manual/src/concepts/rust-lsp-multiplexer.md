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
- Memory saved: one full `rust-analyzer` (2–8 GB, by the size of the Cargo
  workspace) per extra `codescout` instance.

## Cap on the servers of the machine

Each project root and each linked worktree has its own `rust-analyzer`, and one can hold several GB.
So codescout aims at one server for each 16 GiB of RAM, and always allows two.

- Over the cap, the servers that were unused for longest end, within about 10 seconds. A session that
  used one gets a new server at its next call, after a cold start.
- A server used in the last 2 minutes stays. So a call always gets its server, and the count can pass
  the cap for a time.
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
