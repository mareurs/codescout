---
kind: entry
status: in-force
title: MCP Binary Symlink
anchors:
- scripts/rb.sh sha256:8fea85aa06574ffa20431a492733d0fd45243d280299ffb431570931c8327ef5
- scripts/stale-servers.sh sha256:f7fc8a371a99ad23e904b4d9ad847ed4bfb41e53de09176c72ae9d555af17661
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 in-force confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-26 in-force confirmed codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
revisit_by: 2027-02-21
status_since: 2026-12-26
---

`~/.cargo/bin/codescout` is a symlink to `target/release/codescout`.
- `cargo build` (dev profile) does NOT update the live binary. Build with `./scripts/rb.sh` (wraps `cargo rb` = `build --release --features server-stack`; refuses a HEAD behind origin).
- After a release build, a Claude Code session with a launcher takes the release by itself; without one, type `/mcp` once. A job or another active project holds it back, and a build that failed twice is given up: `workspace(action="status")` shows `blocked_by`; if it stays, type `/mcp`. Only `rb.sh` marks the release for the launchers; after another build run `./scripts/rb.sh --mark`.
- If the symlink is missing after `cargo clean`: `ln -sf "$(pwd)/target/release/codescout" ~/.cargo/bin/codescout`.

Stale processes after a rebuild:
- `/mcp` refreshes the SERVER, not the LSP muxes. A mux is keyed by project hash and shared across sessions, so a fresh server attaches to whichever mux holds the socket.
- Binary mtime, the symlink, a clean `git status` and the reconnect all report fresh while stale images run. The only signal is `readlink /proc/<pid>/exe` over `pgrep -x codescout`: the kernel appends ` (deleted)` when the running image was replaced.
- Run `scripts/stale-servers.sh`. It reports servers and muxes as separate populations, never a combined total.
- A stale mux self-heals once idle past its `--idle-timeout` (180s Rust, 300s Kotlin).
- A stale server with no launcher never self-heals: `codescout start` has no idle-timeout option, so it lives as long as the `claude` process that spawned it. Only `/mcp` or that session exiting clears it.
- A launcher is the `codescout start` process above a `--launched-by` server. On a replaced binary it needs no action, and neither does the old server that it keeps for a while after a swap.
- Tell server from mux by the process's own cmdline (`mux --socket` = mux), not the parent's. `readlink /proc/<ppid>/cwd` names the window to reconnect.
- Do NOT `pkill`. Every stale process had a live parent. The remedy is `/mcp` in the owning session, where it has no launcher.
- Stale servers accumulate once per rebuild per live session. Measured 2026-09-02: 17 servers (11 stale), 3 muxes (0 stale). Treat any count as an instant and a floor.
- The fix's author is in the stale population by default: without a launcher a rebuild does not move a session out, only its own `/mcp` does.
- Freshness is per-TRANSPORT. A session can be fresh on the CLI (`./target/debug/codescout doctor`) and stale on MCP, so reads look fine while writes are stale.
- A stale server's refusal text (e.g. "do not read or edit it directly") reads as the guard working and hides the staleness.
- Probe a code path the fix CHANGED, with a fixture that can fail: a file with `id: <16-hex>` and no `entry_prefix` (pre-fix refuses, post-fix reads). A file with no `id:` succeeds in both worlds.
- Self-check exists only for indexing: `exe_is_deleted()` (`src/retrieval/index_state.rs`) feeds `guard_stale_binary` (`src/retrieval/sync.rs`), which refuses re-indexing. No envelope advisory exists.
- [[bug-fix-session-log:F-84]] in `bug-fix-session-log`.

## Reaffirmed

2026-12-21: Checked scripts/rb.sh (8b21ace67 added warn_ungated_rust) and scripts/stale-servers.sh (b2424531a repointed bug paths); symlink, cargo rb, /mcp, and server/mux separation rules are unchanged.
