---
kind: entry
status: inbox
title: with-slot.sh cargo fails at once with sccache Connection refused while sccache answers from the same shell
created: 2026-12-21
entry_kind: friction
friction_kind: misleading-output
log:
- '2026-12-21 inbox created codescout:efe9e4c6-e149-4841-bca8-37df01d29fd8'
session: efe9e4c6-e149-4841-bca8-37df01d29fd8
severity: low
status_since: 2026-12-21
tool: with-slot.sh
---

2026-12-21 ~12:00-12:50 EET, three runs of `TMPDIR=$HOME/.cache/codescout-efe9e4c6-tmp CARGO_BUILD_JOBS=2 ./scripts/with-slot.sh cargo check --no-default-features --features dashboard --bin codescout` (main checkout) ended in 1 s with:

  error: process didn't exit successfully: `sccache .../rustc -vV` (exit status: 2)
  sccache: error: Connection to server timed out: Os { code: 111, kind: ConnectionRefused }

At the same time the server listened on 127.0.0.1:4226 (pid 3004814, TMPDIR=~/.cache/codescout-test-tmp, which exists), and from the same shell and from a background run_command job `sccache <rustc> -vV` returned `rustc 1.99.1`, with and without my TMPDIR. The first run of the same check (no TMPDIR set) ran 21 min and was killed by earlyoom (SIGTERM to rustc), so sccache worked then. Not reproduced under with-slot.sh: both slots were held when I tried. Cause unknown; sccache_server_fix (slot-pool.sh:1128) is the first suspect, not verified. Cost: 3 retries and about 1 h, no verdict on the `dashboard` feature arm of default_sigpipe_for_filters. Logs: ~/.cache/codescout-efe9e4c6-tmp/dash-check{2,3,4}.log.

Second report, session 054d2aa0, 2026-12-21 12:25-12:50, a linked worktree (.worktrees/supersede-reach), `scripts/with-slot.sh cargo test --lib <name>` (slot-0 leased): reproduced under with-slot.sh, 4 runs out of 4, 1 s each, same message. In the same lease and the same environment (CARGO_TARGET_DIR=slot-0, TMPDIR=~/.cache/codescout-test-tmp) `with-slot.sh bash -c "sccache rustc -vV"` printed rustc 1.99.1 and `sccache --show-stats` answered; only the `sccache rustc -vV` that cargo itself runs was refused. No SCCACHE_* variable was set. Workaround that worked: `RUSTC_WRAPPER= scripts/with-slot.sh cargo test ...` (sccache_server_fix returns at once for an empty wrapper); cargo then compiled the workspace crates and kept the warm dependencies of the slot. Not found: why the client run by cargo cannot connect.
