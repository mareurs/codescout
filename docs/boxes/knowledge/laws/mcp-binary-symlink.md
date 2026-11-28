---
kind: entry
status: in-force
title: MCP Binary Symlink
anchors:
- scripts/rb.sh sha256:7a970f94ac82d6802691edc4a2e067d2344632bb7ccd4d76d4d502ab411b0a14
- scripts/stale-servers.sh sha256:e252666cc6d5ee3a88634287b8576f6d248a040fb1ab42cd90283de864760d0e
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 in-force confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
revisit_by: 2027-02-21
status_since: 2026-11-26
---

`~/.cargo/bin/codescout` is a symlink to `target/release/codescout`.
- `cargo build` (dev profile) does NOT update the live binary. Build with `./scripts/rb.sh` (wraps `cargo rb` = `build --release --features server-stack`; refuses a HEAD behind origin).
- After a release build, run `/mcp` to reconnect.
- If the symlink is missing after `cargo clean`: `ln -sf "$(pwd)/target/release/codescout" ~/.cargo/bin/codescout`.

Stale processes after a rebuild:
- `/mcp` refreshes the SERVER, not the LSP muxes. A mux is keyed by project hash and shared across sessions, so a fresh server attaches to whichever mux holds the socket.
- Binary mtime, the symlink, a clean `git status` and the reconnect all report fresh while stale images run. The only signal is `readlink /proc/<pid>/exe` over `pgrep -x codescout`: the kernel appends ` (deleted)` when the running image was replaced.
- Run `scripts/stale-servers.sh`. It reports servers and muxes as separate populations, never a combined total.
- A stale mux self-heals once idle past its `--idle-timeout` (180s Rust, 300s Kotlin).
- A stale server never self-heals: `codescout start` has no idle-timeout option, so it lives as long as the `claude` process that spawned it. Only `/mcp` or that session exiting clears it.
- Tell server from mux by the process's own cmdline (`mux --socket` = mux), not the parent's. `readlink /proc/<ppid>/cwd` names the window to reconnect.
- Do NOT `pkill`. Every stale process had a live parent. The remedy is `/mcp` in the owning session.
- Stale servers accumulate once per rebuild per live session. Measured 2026-09-02: 17 servers (11 stale), 3 muxes (0 stale). Treat any count as an instant and a floor.
- The fix's author is in the stale population by default: a rebuild does not move a session out, only its own `/mcp` does.
- Freshness is per-TRANSPORT. A session can be fresh on the CLI (`./target/debug/codescout doctor`) and stale on MCP, so reads look fine while writes are stale.
- A stale server's refusal text (e.g. "do not read or edit it directly") reads as the guard working and hides the staleness.
- Probe a code path the fix CHANGED, with a fixture that can fail: a file with `id: <16-hex>` and no `entry_prefix` (pre-fix refuses, post-fix reads). A file with no `id:` succeeds in both worlds.
- Self-check exists only for indexing: `exe_is_deleted()` (`src/retrieval/index_state.rs`) feeds `guard_stale_binary` (`src/retrieval/sync.rs`), which refuses re-indexing. No envelope advisory exists.
- [[bug-fix-session-log:F-84]] in `bug-fix-session-log`.
