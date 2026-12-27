---
kind: entry
status: fixed-verified
title: 'with-slot.sh turn stays taken after the lease ends: a language-server mux a test started inherits the lock'
closed: 2026-12-27
created: 2026-12-26
entry_kind: friction
log:
- '2026-12-26 inbox created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
- '2026-12-27 inbox -> fixing codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-27 fixing -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-27
---

Seen 2026-12-26 17:48 in a linked worktree: a `with-slot.sh` lease that ran `cargo test --test cli_index` had ended, and the machine's build turn stayed taken for up to about 3 more minutes. The language-server mux that the test left behind had the turn's lock file open (reported by the agent that ran it).

**Confirmed 2026-12-26 19:49:** after a lease from the same worktree ended, `lslocks` named `codescout mux` (parent systemd, `--idle-timeout 180`, started by the test build of the leased slot) as the only holder of `turn.lock`, while three other runs waited. The turn was free as soon as that process was stopped. `turn.lock` itself still named the ended lease, so the wait line sends the reader to a process that is gone.

**Cause (read in the code):** `scripts/slot-pool.sh` opens the turn lock on a descriptor (`GATE_TURN_FD`) that child processes inherit. The mux is a daemon that lives on until its idle limit, so it keeps the turn too.

**Fix (proposal):** the mux closes the descriptors it inherited (or the spawn of it does), or `tests/cli_index.rs` stops the mux it started. Related: 2026-12-26-with-slot-sh-turn-lock-is-not-first-come-a-run-waited-over-2.

## Now

Fixed in `f6da49b1d` and `ea8f404f9` (merged into `experiments` at `db7f69175`; full gate green on `95cede0bf` with `15,571` Rust + `3,461` Python tests, `0 failed`, installed via `./scripts/rb.sh` at 06:41 local).

- Added shared `#[cfg(unix)]` helpers `platform::close_inherited_fds_on_exec` (Linux `SYS_close_range(..., CLOSE_RANGE_CLOEXEC)` with precomputed `open_max` + `fcntl(F_SETFD, FD_CLOEXEC)` fallback, preserving Rust's exec-error pipe) and `platform::close_inherited_fds_now`.
- Applied `close_inherited_fds_on_exec` to detached daemon spawns in `src/lsp/manager.rs`, `src/peer/launch.rs`, `src/lsp/mux/process.rs`, and `src/librarian/tools/reindex_derived.rs`, plus startup `close_inherited_fds_now()` in `src/main.rs` for `mux` and `peer-serve`.
- Live-verified on 2026-12-27 against the installed release binary `~/.cargo/bin/codescout` (`95cede0bf`): spawned `codescout mux` directly with an inherited non-CLOEXEC `LOCK_EX` flock fd (`close_fds=False`), waited for `ready`, closed the parent's fd, and confirmed `LOCK_EX | LOCK_NB` immediately succeeded (`FREE`) while `codescout mux` and its fake LSP child remained alive (and exited `rc=0` in `515.9 ms` on `SIGTERM`).
