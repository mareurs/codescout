---
kind: entry
status: open
title: On the desktop the swap on disk grows by 1 to 3 GiB in 30 s with 48 GiB of memory free; the cause is not known
created: 2026-12-28
direction: box
entry_kind: residual
log:
- '2026-12-28 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
source: RAM tier on demand, session e8ce5bac (2026-12-29)
status_since: 2026-12-28
---

**What:** on the desktop ("ripper") the swap in use on disk grows by 1 to 3 GiB in 30 s with 48 GiB or more of `MemFree`, so the swapfiles write to the SSD without a shortage of memory. This works against the reason for the RAM tier. First seen in the store bench of 2026-12-29 (0.2 to about 30 GiB of swap, about 15 GiB of it on disk, `MemAvailable` 59 GiB or more).

**Measured (2026-12-29 01:34 to 01:44, every 15 s):** `pswpout` rose by about 2.1 million pages (about 8.2 GiB) in bursts; zram0 (16 GiB) stayed full, so new swap goes to the swapfiles. `vm.swappiness=20`. `/proc/vmstat`: `compact_stall 66418`, `pgsteal_kswapd 247970080`, `pgsteal_direct 2861294`, `pgsteal_proactive 0`. Transparent hugepages `always`, defrag `defer+madvise`. No cgroup that existed then had reached a memory limit (`memory.events`: high 0, max 0).

**Not known:** the cause. Hypothesis, not tested: reclaim for high-order (hugepage) allocations. A short-lived cgroup with a limit is not excluded, because it was gone when `memory.events` was read.

**What stops it:** the test changes a system setting, which needs the operator (sudo).

**Done when:** a sample during a burst names the cause (`perf trace` or `bpftrace` on `vmscan:mm_vmscan_wakeup_kswapd` with its order, or a run with `transparent_hugepage/enabled=madvise`), or a larger zram0 keeps the swap off the disk.
