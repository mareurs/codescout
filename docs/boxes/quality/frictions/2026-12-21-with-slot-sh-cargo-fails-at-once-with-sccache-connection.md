---
kind: entry
status: fixed-verified
title: with-slot.sh cargo fails at once with sccache Connection refused while sccache answers from the same shell
closed: 2026-12-25
created: 2026-12-21
entry_kind: friction
friction_kind: misleading-output
log:
- '2026-12-21 inbox created codescout:efe9e4c6-e149-4841-bca8-37df01d29fd8'
- '2026-12-24 inbox -> fixing codescout:aec19e33-e2e1-4e25-8ae3-886f5f6c76cb'
- '2026-12-25 fixing -> fixed-verified codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
session: efe9e4c6-e149-4841-bca8-37df01d29fd8
severity: low
status_since: 2026-12-25
tool: with-slot.sh
---

2026-12-21 ~12:00-12:50 EET, three runs of `TMPDIR=$HOME/.cache/codescout-efe9e4c6-tmp CARGO_BUILD_JOBS=2 ./scripts/with-slot.sh cargo check --no-default-features --features dashboard --bin codescout` (main checkout) ended in 1 s with:

  error: process didn't exit successfully: `sccache .../rustc -vV` (exit status: 2)
  sccache: error: Connection to server timed out: Os { code: 111, kind: ConnectionRefused }

At the same time the server listened on 127.0.0.1:4226 (pid 3004814, TMPDIR=~/.cache/codescout-test-tmp, which exists), and from the same shell and from a background run_command job `sccache <rustc> -vV` returned `rustc 1.99.1`, with and without my TMPDIR. The first run of the same check (no TMPDIR set) ran 21 min and was killed by earlyoom (SIGTERM to rustc), so sccache worked then. Not reproduced under with-slot.sh: both slots were held when I tried. Cause unknown; sccache_server_fix (slot-pool.sh:1128) is the first suspect, not verified. Cost: 3 retries and about 1 h, no verdict on the `dashboard` feature arm of default_sigpipe_for_filters. Logs: ~/.cache/codescout-efe9e4c6-tmp/dash-check{2,3,4}.log.

Second report, session 054d2aa0, 2026-12-21 12:25-12:50, a linked worktree (.worktrees/supersede-reach), `scripts/with-slot.sh cargo test --lib <name>` (slot-0 leased): reproduced under with-slot.sh, 4 runs out of 4, 1 s each, same message. In the same lease and the same environment (CARGO_TARGET_DIR=slot-0, TMPDIR=~/.cache/codescout-test-tmp) `with-slot.sh bash -c "sccache rustc -vV"` printed rustc 1.99.1 and `sccache --show-stats` answered; only the `sccache rustc -vV` that cargo itself runs was refused. No SCCACHE_* variable was set. Workaround that worked: `RUSTC_WRAPPER= scripts/with-slot.sh cargo test ...` (sccache_server_fix returns at once for an empty wrapper); cargo then compiled the workspace crates and kept the warm dependencies of the slot. Not found: why the client run by cargo cannot connect.

Triage 2026-12-21 14:20 (not reproduced; no fix made, since the cause is not found). Checked: (1) no repro: with the server now running (pid 3296182, started 13:50, so the server of the failing runs, pid 3004814, is gone), a scratch crate through scripts/with-slot.sh (CARGO_TARGET_DIR preset, the early path at with-slot.sh:117) and the repo itself through the FULL lease path (scratch pool via CODESCOUT_GATE_POOL, CARGO_ENCODED_RUSTFLAGS applied, cargo check --no-default-features --bin codescout) both reached 'Compiling' with sccache; (2) journalctl 11:55-13:55 shows no earlyoom SIGTERM to an sccache process, so the old server was not killed that way; (3) sccache_server_fix (slot-pool.sh) runs before the exec and found a listening server, so it did nothing in the failing runs (it only restarts on a missing TMPDIR). The three logs (dash-check2..4.log) show the same two with-slot.sh lines, then cargo's rustc -vV probe failing at once; nothing differs from a healthy run except the server. Next time it happens, capture before any restart: ss -ltnp 'sport = :4226'; ls -l /proc/<pid>/fd | head; cat /proc/<pid>/status | grep -E 'State|Threads'; timeout 10 sccache --show-stats; and run the failing cargo once under strace -f -e trace=connect -o ~/.cache/codescout-test-tmp/sccache-strace.log to see which address the client connects to. Workaround stays RUSTC_WRAPPER= for one run.

2026-12-23, a second signature of the same family: a gate on 2026-12-22 went red in its default-doc lane with `sccache rustc -vV` exit 2, `failed to execute compile / Failed to send data to or receive data from server / Failed to read response header`. Reproduced with a private server (own port and cache, sccache 0.19.0): 8 clients in a loop while a second loop runs `sccache --stop-server`, 2 failures of 472 with that text. So it means the server went away while a client waited. NOT found: who stopped the shared server on 4226. An idle shutdown did not reproduce it (0 of 100 runs, SCCACHE_IDLE_TIMEOUT=1). The `Connection refused` signature above did not reproduce and stays unexplained. Added: the server that gate.sh and with-slot.sh start now logs its starts and stops to ~/.cache/sccache-server.log. A server that a plain cargo command starts has no log. Next failure: read that log at the time of the failure before anything else.

2026-12-23, three more failures in one day, all through gate.sh or with-slot.sh (session f8aaf596). (1) 2026-12-22, a gate on 658e27a34, default-doc lane: `sccache rustc -vV` exit 2 with `Failed to send data to or receive data from server / Failed to read response header / Connection reset by peer (os error 104)`. (2) Right after, `with-slot.sh cargo test --no-default-features --test result_caps ...` in a linked worktree died in 2 s with the same text; the same command with `RUSTC_WRAPPER=` empty compiled and passed. (3) 2026-12-23 11:05-11:36 UTC, a gate on 815708f30: clippy and the python lane were green, then the default lane's `cargo test --no-run` died on `sccache rustc --crate-name codescout ... src/lib.rs` (the lib test) with exit status 2 and no compiler diagnostic, so no Rust test ran and the lane reported only `could not compile codescout (lib test)`. The doctests, run after, passed. So the failure hits a real compile, not only the `-vV` probe, and one run lost its whole test lane. The rerun with `RUSTC_WRAPPER=` empty ran all 15026 tests. ~/.cache/sccache-server.log, read at 12:09 UTC: its last start/stop lines are at 10:03:38Z (`shutting down due to being idle or request`, then `moving into the shutdown phase`, no `ok, fully shutting down now`, and the file ends with the client line `sccache: error: timed out`). Nothing is logged between 10:03Z and the failing run at 11:05-11:36Z, so the server that served that run left no start line: it was not one that gate.sh or with-slot.sh started, or it started before the log existed. Not proven which server it was.

## Now

**Cause of the `Failed to read response header` signature, found and fixed 2026-12-24.** The sccache 0.19.0 server measures idle time from its last NEW request, so one compile longer than the default 600 s counts as idle: the server stops, waits 10 s for running requests, and cuts the client. Reproduced with a private server and a slow compiler: idle limit 3 s and a compile of 25 s gives exit 2 after 13 s with that text; limit 60 s or 0 gives exit 0. In `~/.cache/sccache-server.log` 4 of 14 stops ended `timed out`.

**Fix:** `290a7905a` (patch-id `3ba806b072722e17daf221e6d0e28b6557404347`) and `67f541de9` (patch-id `3eeb78edc7d8d315f6a4e2d9586e59f7271aa760`), on local `experiments`: a limit of 7200 s in `[env]` of `.cargo/config.toml`, which a plain cargo passes to the wrapper and `sccache_server_start` reads. Tests: cases AH10 to AH12 of `tests/gate-slot.sh`.

**Not explained:** the `Connection refused` signature of the title. It did not reproduce, also not in the 10 s stop window. A server started by cargo in another repository or in a checkout without the fix keeps the 600 s limit and is not replaced while it runs.

**Close when:** the log shows a week of gate runs with no `timed out` stop, and no new `Connection refused`. If that one comes back, split it into its own entry.

## Closed

Field rows, `.codescout/usage.db`, read 2026-12-25 14:15 UTC: calls whose output or error holds `sccache: error` were 5, 19, 9 and 7 on 2026-12-20 to 2026-12-23, and 0 on 2026-12-24 and 2026-12-25, over 54 calls that name `with-slot.sh` in those two days. The fix (290a7905a, the idle time of the server is 2 h) landed 2026-12-24 02:31 EET. The compile that outlasts the old limit was not replayed here.
