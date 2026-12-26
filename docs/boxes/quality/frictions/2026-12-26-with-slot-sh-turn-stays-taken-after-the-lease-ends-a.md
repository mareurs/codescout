---
kind: entry
status: inbox
title: 'with-slot.sh turn stays taken after the lease ends: a language-server mux a test started inherits the lock'
created: 2026-12-26
entry_kind: friction
log:
- '2026-12-26 inbox created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
severity: low
status_since: 2026-12-26
---

Seen 2026-12-26 17:48 in a linked worktree: a `with-slot.sh` lease that ran `cargo test --test cli_index` had ended, and the machine's build turn stayed taken for up to about 3 more minutes. The language-server mux that the test left behind had the turn's lock file open (reported by the agent that ran it).

**Confirmed 2026-12-26 19:49:** after a lease from the same worktree ended, `lslocks` named `codescout mux` (parent systemd, `--idle-timeout 180`, started by the test build of the leased slot) as the only holder of `turn.lock`, while three other runs waited. The turn was free as soon as that process was stopped. `turn.lock` itself still named the ended lease, so the wait line sends the reader to a process that is gone.

**Cause (read in the code):** `scripts/slot-pool.sh` opens the turn lock on a descriptor (`GATE_TURN_FD`) that child processes inherit. The mux is a daemon that lives on until its idle limit, so it keeps the turn too.

**Fix (proposal):** the mux closes the descriptors it inherited (or the spawn of it does), or `tests/cli_index.rs` stops the mux it started. Related: 2026-12-26-with-slot-sh-turn-lock-is-not-first-come-a-run-waited-over-2.
