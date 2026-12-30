---
kind: entry
status: open
title: In January 2027, check in the pool log of the 54 GiB laptop whether the queue and the tree per checkout help
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:46cdbba8-110b-45da-857b-94a43c02f8ca'
status_since: 2026-12-30
---

**Since:** 2615bb588 (2026-12-30). A machine of 40 to 96 GiB runs two builds at a time (a third with 30 GiB free) in a queue, and has eight disk trees.

**Before** (`~/.local/state/codescout/gate-pool.log`, 2026-12-30 09:32 to 11:39): 26 of 31 leases waited, 4.3 h in all, median 550 s, 2 gave up after 1800 s, 11 were overtaken; slot 1 changed checkout in 15 of 15 leases.

**Check on or after 2027-01-06:**

- `turn_waited` and `turn_refused`: count, median, and per lease.
- `lease` lines of `with-slot.sh`: the share that got the tree of its own checkout. Low while worktrees hold older scripts: their leases reclaim the free slots 2 and up (KEEP 2) and take no permit. Count those worktrees first (`git worktree list`, then grep `MID_POOL_TREES` in each `scripts/slot-pool.sh`).
- `peak_own_mb` of slots 1 to 7 and the free space of the disk.

**First hour** (same log, 2026-12-30 13:10 to 14:13, 54 leases): 44 waited in the queue, median 100 s, longest 310 s, 4,630 s in all, no wait for "all 2 disk slots". From 09:32 to 13:10 it was 64 leases, 50 waits, median 290 s, longest 1,650 s, 22,040 s in all. 48 of 55 leases got the tree that their checkout used last, and the other 7 were the first lease of a checkout. Not a controlled comparison: the runs differ, and the laptop moved to the performance profile that day. At 14:13, 16 of 24 checkouts still held the older scripts; none of them took a lease after 13:10.

**Measured once only:** a one-line edit rebuilt the `--lib` tests in 32 s, and an empty tree took 262 of 297 Rust units from sccache in 132 s.

**Not measured:** the third build at 30 GiB free, `CODESCOUT_RUSTC_THREADS` on a machine of 96 GiB or more (off by default there), and the `-Zthreads` frontend after the next move of the toolchain pin.
