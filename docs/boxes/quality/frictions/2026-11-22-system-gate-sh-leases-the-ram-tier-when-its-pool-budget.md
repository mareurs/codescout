---
kind: entry
status: inbox
title: 'system: gate.sh leases the RAM tier when its pool budget reads as covered, and the run dies on ENOSPC before any test runs'
tags:
- system
- harness-script
created: 2026-11-22
entry_kind: friction
friction_kind: gate-too-loose
log:
- '2026-11-22 inbox created codescout:aa3454c4-0a4b-4366-80af-78f3a68c2c28'
session: aa3454c4-0a4b-4366-80af-78f3a68c2c28
severity: med
status_since: 2026-11-22
tool: scripts/gate.sh
---

**Tags (planned, the box has none yet):** system, harness-script

**Observed 2026-11-22.** `./scripts/gate.sh` ended with `GATE EXITS -> FMT=0 CLIPPY=0 LEAN=101 DEFAULT=101` after 4 min 18 s. Both Rust test lanes stopped at the build: `error: couldn't create a temp dir: No space left on device (os error 28) at path "/var/cache/codescout-gate-ram/pool/slot-1/debug/deps/rmeta..."`. No test ran, so the exit says nothing about the code.

**Measured at that moment.** `df -h /var/cache/codescout-gate-ram` read `/dev/zram1  44G  43G  29M  100%`. `du -sh` of the three slots read 21G, 9.6G and 14G. Minutes later the same mount read 70% (14G free), because another session emptied slot-2, and the next `./scripts/gate.sh` ran to the end (713 s).

**Why it is a friction.** The lease header says the RAM tier is leased when "a zram mount with MemAvailable above the floor and the pool budget covered" holds. Here it was leased and could not hold a cold build. The run then fails after the clippy lane, which costs minutes, and the lean and default exits (101) read like a compile failure of the change.

**What I did not establish.** Which check admitted the lease, and whether a second session grew a slot after the lease was taken. I did not read `scripts/slot-pool.sh`.
